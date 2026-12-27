//! Position-independent canonical JSON structural key (`ExpressionKey`) serialization over flat nodes.

use super::super::constants::SCRATCH_RETAIN_BYTES;
use super::super::schemas;
use super::super::types::{FactMiss, JsonNode, SourceText};
use super::facts;
use core::cell::RefCell;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonEscapeState, JsonField, JsonNodeKind};

/// Zero-alloc `with_fact_bytes` path for `SyntaxProperty::ExpressionKey` using a reusable scratch buffer.
pub(in super::super) fn with_expression_key_bytes<R>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let outcome = match write_expression_key(nodes, node, source, &mut buf) {
        Ok(()) => FactBytesMatch::Found(inspect(buf.as_bytes())),
        Err(_) => FactBytesMatch::Absent,
    };
    if buf.capacity() > SCRATCH_RETAIN_BYTES {
        buf.clear();
        buf.shrink_to(SCRATCH_RETAIN_BYTES);
    }
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.capacity() {
        *slot = buf;
    }
    outcome
}

/// Position-independent canonical JSON structural key for `ExpressionKey` comparison.
pub(super) fn expression_key(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut out = String::with_capacity(32_usize);
    write_expression_key(nodes, node, source, &mut out)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: out.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Format the canonical JSON structural key for `node` into `out`.
fn write_expression_key(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    out: &mut String,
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
        decode_scratch: String::new(),
        key_arena: String::new(),
        members: Vec::new(),
    };
    writer.prepare_sorted_members(node.0, u32::from(flat.subtree_end()));

    let mut stack = Vec::with_capacity(16_usize);
    if flat.kind() == JsonNodeKind::Member {
        stack.push(CanonicalStep::Node(node.0.saturating_add(2_u32)));
        stack.push(CanonicalStep::KeyNode(node.0.saturating_add(1_u32)));
    } else {
        stack.push(CanonicalStep::Node(node.0));
    }
    while let Some(step) = stack.pop() {
        match step {
            CanonicalStep::Punct(text) => writer.out.push_str(text),
            CanonicalStep::StringNode(str_idx) => {
                if let Some(&str_flat) = writer.nodes.get(schemas::u32_to_usize(str_idx)) {
                    writer.write_string_flat(str_flat);
                }
            }
            CanonicalStep::KeyNode(key_idx) => {
                if let Some(&key_flat) = writer.nodes.get(schemas::u32_to_usize(key_idx)) {
                    writer.write_string_flat(key_flat);
                }
                writer.out.push(':');
            }
            CanonicalStep::ArrayNext { child, end } => {
                if child < end
                    && let Some(&child_flat) = writer.nodes.get(schemas::u32_to_usize(child))
                {
                    let child_end = u32::from(child_flat.subtree_end());
                    if child_end < end {
                        stack.push(CanonicalStep::ArrayNext {
                            child: child_end,
                            end,
                        });
                        stack.push(CanonicalStep::Punct(","));
                    }
                    stack.push(CanonicalStep::Node(child));
                }
            }
            CanonicalStep::ObjectEmit { obj_idx, idx } => {
                if let Some(&(_, _, _, _, key_idx, val_idx)) = writer.members.get(idx) {
                    let next_idx = idx.saturating_add(1_usize);
                    if writer
                        .members
                        .get(next_idx)
                        .is_some_and(|entry| entry.0 == obj_idx)
                    {
                        stack.push(CanonicalStep::ObjectEmit {
                            obj_idx,
                            idx: next_idx,
                        });
                        stack.push(CanonicalStep::Punct(","));
                    }
                    stack.push(CanonicalStep::Node(val_idx));
                    stack.push(CanonicalStep::KeyNode(key_idx));
                }
            }
            CanonicalStep::Node(node_idx) => writer.expand_node(node_idx, &mut stack),
        }
    }
    Ok(())
}

/// One pending work item for single-worklist canonical JSON serialization.
enum CanonicalStep {
    /// Serialize the flat JSON node at this preorder index.
    Node(u32),
    /// Emit a quoted canonical string for the string node at this index.
    StringNode(u32),
    /// Emit a literal delimiter.
    Punct(&'static str),
    /// Emit the escaped property key for the string node at `key_idx` followed by `:`.
    KeyNode(u32),
    /// Advance through array element children in forward preorder order.
    ArrayNext {
        /// Preorder index of the next array element child.
        child: u32,
        /// Exclusive subtree end index of the enclosing array.
        end: u32,
    },
    /// Emit one pre-sorted object member at `idx` belonging to `obj_idx`.
    ObjectEmit {
        /// Preorder index of the owning `JsonNodeKind::Object` node.
        obj_idx: u32,
        /// Index into the sorted `CanonicalWriter::members` slice.
        idx: usize,
    },
}

/// Reusable state for two-phase flat canonical JSON expression-key serialization.
struct CanonicalWriter<'a, 'out> {
    /// Borrowed flat preorder JSON nodes.
    nodes: &'a [FlatNode<JsonNodeKind, JsonField>],
    /// Borrowed JSON source text.
    source: SourceText<'a>,
    /// Accumulated canonical JSON key output.
    out: &'out mut String,
    /// Scratch buffer decoding one escaped string at a time.
    decode_scratch: String,
    /// Scratch arena holding decoded object member keys for sorting.
    key_arena: String,
    /// Sorted `(obj_idx, key_start, key_end, member_start, key_idx, val_idx)` entries.
    members: Vec<(u32, usize, usize, u32, u32, u32)>,
}

impl CanonicalWriter<'_, '_> {
    /// Pre-collect and canonically sort all object members within `[start, end)`.
    fn prepare_sorted_members(&mut self, start: u32, end: u32) {
        let mut open_objects: Vec<(u32, u32)> = Vec::with_capacity(8_usize);
        let mut cur = start;
        while cur < end {
            if let Some(&(_, obj_end)) = open_objects.last()
                && obj_end <= cur
            {
                if open_objects.pop().is_none() {
                    break;
                }
                continue;
            }
            if let Some(&cur_flat) = self.nodes.get(schemas::u32_to_usize(cur)) {
                if cur_flat.kind() == JsonNodeKind::Object {
                    open_objects.push((cur, u32::from(cur_flat.subtree_end())));
                } else if cur_flat.kind() == JsonNodeKind::Member
                    && let Some(&(obj_idx, _)) = open_objects.last()
                {
                    let key_idx = cur.saturating_add(1_u32);
                    if let Some(&key_flat) = self.nodes.get(schemas::u32_to_usize(key_idx)) {
                        let key_start = self.key_arena.len();
                        let inner = facts::string_inner_slice(key_flat, self.source);
                        match key_flat.kind().escape_state() {
                            JsonEscapeState::Plain => self.key_arena.push_str(inner),
                            JsonEscapeState::Escaped => {
                                facts::decode_json_string_into(inner, &mut self.key_arena);
                            }
                        }
                        self.members.push((
                            obj_idx,
                            key_start,
                            self.key_arena.len(),
                            u32::from(cur_flat.start()),
                            key_idx,
                            cur.saturating_add(2_u32),
                        ));
                    }
                } else {
                    // Other flat node kinds do not register object members.
                }
            }
            cur = cur.saturating_add(1_u32);
        }
        let keys = self.key_arena.as_str();
        self.members.sort_unstable_by(|lhs, rhs| {
            let mut lhs_key = "";
            if let Some(sub) = keys.get(lhs.1..lhs.2) {
                lhs_key = sub;
            }
            let mut rhs_key = "";
            if let Some(sub) = keys.get(rhs.1..rhs.2) {
                rhs_key = sub;
            }
            lhs.0
                .cmp(&rhs.0)
                .then_with(|| lhs_key.cmp(rhs_key))
                .then_with(|| lhs.3.cmp(&rhs.3))
        });
    }

    /// Append the canonical quoted representation of one string literal node into `self.out`.
    fn write_string_flat(&mut self, flat: FlatNode<JsonNodeKind, JsonField>) {
        let inner = facts::string_inner_slice(flat, self.source);
        let text = match flat.kind().escape_state() {
            JsonEscapeState::Plain => inner,
            JsonEscapeState::Escaped => {
                self.decode_scratch.clear();
                if self.decode_scratch.capacity() > 512_usize {
                    self.decode_scratch.shrink_to(512_usize);
                }
                facts::decode_json_string_into(inner, &mut self.decode_scratch);
                self.decode_scratch.as_str()
            }
        };
        self.out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                other => self.out.push(other),
            }
        }
        self.out.push('"');
    }

    /// Emit a leaf value directly or push container expansion steps onto `stack`.
    fn expand_node(&mut self, node_idx: u32, stack: &mut Vec<CanonicalStep>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node_idx)) else {
            return;
        };
        match flat.kind() {
            JsonNodeKind::String | JsonNodeKind::EscapedString => {
                stack.push(CanonicalStep::StringNode(node_idx));
            }
            JsonNodeKind::Number => {
                self.out.push_str("n:");
                self.out.push_str(facts::raw_slice(flat, self.source));
            }
            JsonNodeKind::Boolean => {
                let raw = facts::raw_slice(flat, self.source);
                self.out.push_str(if raw.starts_with('t') {
                    "b:true"
                } else {
                    "b:false"
                });
            }
            JsonNodeKind::Null => self.out.push_str("null"),
            JsonNodeKind::Array => {
                self.out.push('[');
                stack.push(CanonicalStep::Punct("]"));
                let first = node_idx.saturating_add(1_u32);
                let end = u32::from(flat.subtree_end());
                if first < end {
                    stack.push(CanonicalStep::ArrayNext { child: first, end });
                }
            }
            JsonNodeKind::Object => {
                self.out.push('{');
                stack.push(CanonicalStep::Punct("}"));
                let start = self.members.partition_point(|entry| entry.0 < node_idx);
                if self
                    .members
                    .get(start)
                    .is_some_and(|entry| entry.0 == node_idx)
                {
                    stack.push(CanonicalStep::ObjectEmit {
                        obj_idx: node_idx,
                        idx: start,
                    });
                }
            }
            JsonNodeKind::JsonText | JsonNodeKind::Member => {}
        }
    }
}
