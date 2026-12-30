//! Position-independent canonical JSON structural key (`ExpressionKey`) serialization over flat nodes.

use super::super::constants::{
    BOOL_FALSE_KEY, BOOL_TRUE_KEY, CLOSE_BRACE_TEXT, CLOSE_BRACKET_TEXT, COMMA_TEXT, EMPTY_TEXT,
    ESC_BACKSLASH, ESC_CR, ESC_NEWLINE, ESC_QUOTE, ESC_TAB, NULL_KEY, NUM_KEY_PREFIX,
};
use super::super::schemas;
use super::super::types::{
    FactMiss, JsonNode, JsonTextBuf, JsoncEscapePos, MemberIdx, PunctText, SourceText,
};
use super::facts;
use ryo_language::Offset;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonEscapeState, JsonField, JsonNodeKind};

/// Position-independent canonical JSON structural key for `ExpressionKey` comparison.
pub(in super::super) fn expression_key(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut out = JsonTextBuf(String::with_capacity(32_usize));
    write_expression_key(nodes, node, source, &mut out)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: out.0.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Format the canonical JSON structural key for `node` into reusable `out`.
pub(in super::super) fn write_expression_key(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    out: &mut JsonTextBuf,
) -> Result<(), FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    if flat.kind() == JsonNodeKind::JsonText {
        return Err(FactMiss::Inapplicable);
    }
    let mut writer = CanonicalWriter {
        nodes,
        source,
        out,
        decode_scratch: JsonTextBuf(String::new()),
        key_arena: JsonTextBuf(String::new()),
        members: Vec::new(),
    };
    writer.prepare_sorted_members(node, JsonNode(u32::from(flat.subtree_end())));
    writer.serialize_root(node, flat.kind());
    Ok(())
}

/// One pending work item for single-worklist canonical JSON serialization.
enum CanonicalStep {
    /// Serialize the flat JSON node at this preorder index.
    Node(JsonNode),
    /// Emit a quoted canonical string for the string node at this index.
    StringNode(JsonNode),
    /// Emit a literal delimiter.
    Punct(PunctText),
    /// Emit the escaped property key for the string node at `key_idx` followed by `:`.
    KeyNode(JsonNode),
    /// Advance through array element children in forward preorder order.
    ArrayNext {
        /// Preorder index of the next array element child.
        child: JsonNode,
        /// Exclusive subtree end index of the enclosing array.
        end: JsonNode,
    },
    /// Emit one pre-sorted object member at `idx` belonging to `obj_idx`.
    ObjectEmit {
        /// Preorder index of the owning `JsonNodeKind::Object` node.
        obj_idx: JsonNode,
        /// Index into the sorted `CanonicalWriter::members` slice.
        idx: MemberIdx,
    },
}

/// Pre-sorted object member entry used for deterministic key-order serialization.
#[derive(Clone, Copy)]
struct SortedMember {
    /// Owning `Object` node index.
    obj_idx: JsonNode,
    /// Inclusive byte start of the decoded member key inside `key_arena`.
    key_start: JsoncEscapePos,
    /// Exclusive byte end of the decoded member key inside `key_arena`.
    key_end: JsoncEscapePos,
    /// Source start offset of the `Member` node for deterministic duplicate-key tie-breaking.
    member_start: Offset,
    /// Preorder index of the key string node.
    key_idx: JsonNode,
    /// Preorder index of the member value node.
    val_idx: JsonNode,
}

/// Active enclosing object frame tracked during linear member collection.
#[derive(Clone, Copy)]
struct OpenObject {
    /// Preorder index of the `Object` node.
    obj_idx: JsonNode,
    /// Exclusive subtree end index of the `Object` node.
    subtree_end: JsonNode,
}

/// Reusable state for two-phase flat canonical JSON expression-key serialization.
struct CanonicalWriter<'a, 'out> {
    /// Borrowed flat preorder JSON nodes.
    nodes: &'a [FlatNode<JsonNodeKind, JsonField>],
    /// Borrowed JSON source text.
    source: SourceText<'a>,
    /// Accumulated canonical JSON key output.
    out: &'out mut JsonTextBuf,
    /// Scratch buffer decoding one escaped string at a time.
    decode_scratch: JsonTextBuf,
    /// Scratch arena holding decoded object member keys for sorting.
    key_arena: JsonTextBuf,
    /// Sorted object member entries across the target subtree.
    members: Vec<SortedMember>,
}

impl CanonicalWriter<'_, '_> {
    /// Drain the explicit canonical serialization stack starting from `root`.
    fn serialize_root(&mut self, root: JsonNode, kind: JsonNodeKind) {
        let mut stack = Vec::with_capacity(16_usize);
        if kind == JsonNodeKind::Member {
            stack.push(CanonicalStep::Node(JsonNode(root.0.saturating_add(2_u32))));
            stack.push(CanonicalStep::KeyNode(JsonNode(
                root.0.saturating_add(1_u32),
            )));
        } else {
            stack.push(CanonicalStep::Node(root));
        }
        while let Some(step) = stack.pop() {
            match step {
                CanonicalStep::Punct(text) => self.out.0.push_str(text.0),
                CanonicalStep::StringNode(str_idx) => {
                    if let Some(&str_flat) = self.nodes.get(schemas::u32_to_usize(str_idx.0)) {
                        self.write_string_flat(str_flat);
                    }
                }
                CanonicalStep::KeyNode(key_idx) => {
                    if let Some(&key_flat) = self.nodes.get(schemas::u32_to_usize(key_idx.0)) {
                        self.write_string_flat(key_flat);
                    }
                    self.out.0.push(':');
                }
                CanonicalStep::ArrayNext { child, end } => {
                    if child < end
                        && let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child.0))
                    {
                        let child_end = JsonNode(u32::from(child_flat.subtree_end()));
                        if child_end < end {
                            stack.push(CanonicalStep::ArrayNext {
                                child: child_end,
                                end,
                            });
                            stack.push(CanonicalStep::Punct(PunctText(COMMA_TEXT)));
                        }
                        stack.push(CanonicalStep::Node(child));
                    }
                }
                CanonicalStep::ObjectEmit { obj_idx, idx } => {
                    if let Some(&member) = self.members.get(idx.0) {
                        let next_idx = MemberIdx(idx.0.saturating_add(1_usize));
                        if self
                            .members
                            .get(next_idx.0)
                            .is_some_and(|entry| entry.obj_idx == obj_idx)
                        {
                            stack.push(CanonicalStep::ObjectEmit {
                                obj_idx,
                                idx: next_idx,
                            });
                            stack.push(CanonicalStep::Punct(PunctText(COMMA_TEXT)));
                        }
                        stack.push(CanonicalStep::Node(member.val_idx));
                        stack.push(CanonicalStep::KeyNode(member.key_idx));
                    }
                }
                CanonicalStep::Node(node_idx) => self.expand_node(node_idx, &mut stack),
            }
        }
    }

    /// Pre-collect and canonically sort all object members within `[start, end)`.
    fn prepare_sorted_members(&mut self, start: JsonNode, end: JsonNode) {
        let mut open_objects: Vec<OpenObject> = Vec::with_capacity(8_usize);
        let mut cur = start;
        while cur < end {
            if let Some(&top) = open_objects.last()
                && top.subtree_end <= cur
            {
                if open_objects.pop().is_none() {
                    break;
                }
                continue;
            }
            if let Some(&cur_flat) = self.nodes.get(schemas::u32_to_usize(cur.0)) {
                if cur_flat.kind() == JsonNodeKind::Object {
                    open_objects.push(OpenObject {
                        obj_idx: cur,
                        subtree_end: JsonNode(u32::from(cur_flat.subtree_end())),
                    });
                } else if cur_flat.kind() == JsonNodeKind::Member
                    && let Some(&top) = open_objects.last()
                {
                    let key_idx = JsonNode(cur.0.saturating_add(1_u32));
                    if let Some(&key_flat) = self.nodes.get(schemas::u32_to_usize(key_idx.0)) {
                        let key_start = JsoncEscapePos(self.key_arena.0.len());
                        let inner = facts::string_inner_slice(key_flat, self.source);
                        match key_flat.kind().escape_state() {
                            JsonEscapeState::Plain => self.key_arena.0.push_str(inner.0),
                            JsonEscapeState::Escaped => {
                                facts::decode_json_string_into(inner, &mut self.key_arena);
                            }
                        }
                        self.members.push(SortedMember {
                            obj_idx: top.obj_idx,
                            key_start,
                            key_end: JsoncEscapePos(self.key_arena.0.len()),
                            member_start: Offset(u32::from(cur_flat.start())),
                            key_idx,
                            val_idx: JsonNode(cur.0.saturating_add(2_u32)),
                        });
                    }
                } else {
                    // Other flat node kinds do not register object members.
                }
            }
            cur = JsonNode(cur.0.saturating_add(1_u32));
        }
        let keys = self.key_arena.0.as_str();
        self.members.sort_unstable_by(|lhs, rhs| {
            let mut lhs_key = EMPTY_TEXT;
            if let Some(sub) = keys.get(lhs.key_start.0..lhs.key_end.0) {
                lhs_key = sub;
            }
            let mut rhs_key = EMPTY_TEXT;
            if let Some(sub) = keys.get(rhs.key_start.0..rhs.key_end.0) {
                rhs_key = sub;
            }
            lhs.obj_idx
                .cmp(&rhs.obj_idx)
                .then_with(|| lhs_key.cmp(rhs_key))
                .then_with(|| lhs.member_start.cmp(&rhs.member_start))
        });
    }

    /// Append the canonical quoted representation of one string literal node into `self.out`.
    fn write_string_flat(&mut self, flat: FlatNode<JsonNodeKind, JsonField>) {
        let inner = facts::string_inner_slice(flat, self.source);
        let text = match flat.kind().escape_state() {
            JsonEscapeState::Plain => inner.0,
            JsonEscapeState::Escaped => {
                self.decode_scratch.0.clear();
                if self.decode_scratch.0.capacity() > 512_usize {
                    self.decode_scratch.0.shrink_to(512_usize);
                }
                facts::decode_json_string_into(inner, &mut self.decode_scratch);
                self.decode_scratch.0.as_str()
            }
        };
        self.out.0.push('"');
        for ch in text.chars() {
            match ch {
                '"' => self.out.0.push_str(ESC_QUOTE),
                '\\' => self.out.0.push_str(ESC_BACKSLASH),
                '\n' => self.out.0.push_str(ESC_NEWLINE),
                '\r' => self.out.0.push_str(ESC_CR),
                '\t' => self.out.0.push_str(ESC_TAB),
                other => self.out.0.push(other),
            }
        }
        self.out.0.push('"');
    }

    /// Emit a leaf value directly or push container expansion steps onto `stack`.
    fn expand_node(&mut self, node_idx: JsonNode, stack: &mut Vec<CanonicalStep>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node_idx.0)) else {
            return;
        };
        match flat.kind() {
            JsonNodeKind::String | JsonNodeKind::EscapedString => {
                stack.push(CanonicalStep::StringNode(node_idx));
            }
            JsonNodeKind::Number => {
                self.out.0.push_str(NUM_KEY_PREFIX);
                self.out.0.push_str(facts::raw_slice(flat, self.source).0);
            }
            JsonNodeKind::Boolean => {
                let raw = facts::raw_slice(flat, self.source);
                self.out.0.push_str(if raw.0.starts_with('t') {
                    BOOL_TRUE_KEY
                } else {
                    BOOL_FALSE_KEY
                });
            }
            JsonNodeKind::Null => self.out.0.push_str(NULL_KEY),
            JsonNodeKind::Array => {
                self.out.0.push('[');
                stack.push(CanonicalStep::Punct(PunctText(CLOSE_BRACKET_TEXT)));
                let first = JsonNode(node_idx.0.saturating_add(1_u32));
                let end = JsonNode(u32::from(flat.subtree_end()));
                if first < end {
                    stack.push(CanonicalStep::ArrayNext { child: first, end });
                }
            }
            JsonNodeKind::Object => {
                self.out.0.push('{');
                stack.push(CanonicalStep::Punct(PunctText(CLOSE_BRACE_TEXT)));
                let start = self
                    .members
                    .partition_point(|entry| entry.obj_idx < node_idx);
                if self
                    .members
                    .get(start)
                    .is_some_and(|entry| entry.obj_idx == node_idx)
                {
                    stack.push(CanonicalStep::ObjectEmit {
                        obj_idx: node_idx,
                        idx: MemberIdx(start),
                    });
                }
            }
            JsonNodeKind::JsonText | JsonNodeKind::Member => {}
        }
    }
}

/// Cap retained capacity of a reusable JSON text buffer and restore it into `slot`.
#[inline]
pub(in super::super) fn restore_text_buf(mut buf: JsonTextBuf, slot: &mut JsonTextBuf) {
    if buf.0.capacity() > super::super::constants::SCRATCH_RETAIN_BYTES {
        buf.0.clear();
        buf.0
            .shrink_to(super::super::constants::SCRATCH_RETAIN_BYTES);
    }
    if buf.0.capacity() >= slot.0.capacity() {
        slot.0 = buf.0;
    }
}
