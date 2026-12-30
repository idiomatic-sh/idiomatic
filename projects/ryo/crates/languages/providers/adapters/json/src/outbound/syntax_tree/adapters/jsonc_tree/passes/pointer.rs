//! Lazy O(N) parent-indexed, O(depth) zero-alloc RFC 6901 JSON Pointer (`QualifiedName`) resolver.

use super::super::constants::{
    PARENT_STACK_INIT_CAP, RFC6901_SLASH, RFC6901_TILDE, SCRATCH_RETAIN_BYTES,
    SCRATCH_RETAIN_SEGMENTS,
};
use super::super::schemas;
use super::super::types::{ChildPos, JsonNode, JsonText, JsonTextBuf, SourceText};
use super::facts;
use core::fmt::Write as _;
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonEscapeState, JsonField, JsonNodeKind};

/// Parent index and positional child index stored lazily only when `QualifiedName` is queried.
#[derive(Clone, Copy)]
struct ParentSlot {
    /// Preorder index of the direct parent node (`0` for root).
    parent: JsonNode,
    /// Zero-based positional index among the parent's direct children.
    child_index: ChildPos,
}

/// Active container frame tracked during the single linear O(N) [`ParentTable::build`] scan.
#[derive(Clone, Copy)]
struct OpenParent {
    /// Preorder index of this ancestor node.
    node_idx: JsonNode,
    /// Exclusive preorder end index of this ancestor's subtree.
    subtree_end: JsonNode,
    /// Count of direct children attached to this ancestor so far.
    child_count: ChildPos,
}

/// Lazily constructed O(N) parent-link table built at most once per file on first `QualifiedName`.
pub(in super::super) struct ParentTable {
    /// Dense slice indexed by preorder node index.
    slots: Box<[ParentSlot]>,
}

impl ParentTable {
    /// Build the dense parent and child-index table from flat preorder `nodes` in one linear O(N) pass.
    pub(in super::super) fn build(nodes: &[FlatNode<JsonNodeKind, JsonField>]) -> Self {
        let mut slots = Vec::with_capacity(nodes.len());
        let mut stack: Vec<OpenParent> = Vec::with_capacity(PARENT_STACK_INIT_CAP);
        let mut raw_idx = 0_usize;
        while let Some(&flat) = nodes.get(raw_idx) {
            let idx = JsonNode(schemas::usize_to_u32(raw_idx));
            if let Some(&top) = stack.last()
                && top.subtree_end <= idx
            {
                if stack.pop().is_none() {
                    break;
                }
                continue;
            }
            let (parent, child_index) = if let Some(top) = stack.last_mut() {
                let pos = top.child_count;
                top.child_count = ChildPos(pos.0.saturating_add(1_u32));
                (top.node_idx, pos)
            } else {
                (JsonNode(0_u32), ChildPos(0_u32))
            };
            slots.push(ParentSlot {
                parent,
                child_index,
            });
            let end_idx = JsonNode(u32::from(flat.subtree_end()));
            if end_idx.0 > idx.0.saturating_add(1_u32) {
                stack.push(OpenParent {
                    node_idx: idx,
                    subtree_end: end_idx,
                    child_count: ChildPos(0_u32),
                });
            }
            raw_idx = raw_idx.saturating_add(1_usize);
        }
        Self {
            slots: slots.into_boxed_slice(),
        }
    }
}

/// One parent-to-child segment collected bottom-up during O(depth) RFC 6901 pointer resolution.
#[derive(Clone, Copy)]
enum PointerSeg {
    /// Object member key `FlatKind::String` node index.
    Key(JsonNode),
    /// Zero-based array element index.
    Index(ChildPos),
}

/// Outcome of resolving a single node's RFC 6901 JSON Pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum PointerLookup {
    /// Target node was found and formatted into `PointerScratch::output`.
    Found,
    /// Target node index does not exist in the flat node array.
    Absent,
}

/// Reusable scratch buffers for zero-alloc per-node RFC 6901 pointer materialization.
pub(in super::super) struct PointerScratch {
    /// Bottom-up segments from target node to root, formatted in reverse.
    segments: Vec<PointerSeg>,
    /// Reusable buffer for decoding escaped member keys.
    key_buf: JsonTextBuf,
    /// Reusable formatted RFC 6901 pointer output buffer.
    output: JsonTextBuf,
}

impl PointerScratch {
    /// Construct an empty reusable pointer scratch set.
    pub(in super::super) const fn empty() -> Self {
        Self {
            segments: Vec::new(),
            key_buf: JsonTextBuf(String::new()),
            output: JsonTextBuf(String::new()),
        }
    }

    /// Borrow the formatted RFC 6901 pointer slice produced by [`Self::fill_pointer`].
    #[inline]
    pub(in super::super) fn as_text(&self) -> JsonText<'_> {
        JsonText(self.output.0.as_str())
    }

    /// Cap reusable scratch allocations and restore into `slot` if larger than its current buffer.
    pub(in super::super) fn restore_into(mut self, slot: &mut Self) {
        if self.output.0.capacity() > SCRATCH_RETAIN_BYTES {
            self.output.0.clear();
            self.output.0.shrink_to(SCRATCH_RETAIN_BYTES);
        }
        if self.key_buf.0.capacity() > SCRATCH_RETAIN_BYTES {
            self.key_buf.0.clear();
            self.key_buf.0.shrink_to(SCRATCH_RETAIN_BYTES);
        }
        if self.segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
            self.segments.clear();
            self.segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
        }
        if self.output.0.capacity() >= slot.output.0.capacity() {
            *slot = self;
        }
    }

    /// Escape one reference token per RFC 6901 §3 (`~` -> `~0`, `/` -> `~1`) into `output`.
    fn push_rfc6901_segment(output: &mut JsonTextBuf, token: JsonText<'_>) {
        output.0.push('/');
        let mut needs_escape = false;
        for &byte in token.0.as_bytes() {
            if byte == b'~' || byte == b'/' {
                needs_escape = true;
                break;
            }
        }
        if !needs_escape {
            output.0.push_str(token.0);
            return;
        }
        for ch in token.0.chars() {
            match ch {
                '~' => output.0.push_str(RFC6901_TILDE),
                '/' => output.0.push_str(RFC6901_SLASH),
                other => output.0.push(other),
            }
        }
    }

    /// Populate `self.output` with the RFC 6901 JSON Pointer for `node`.
    pub(in super::super) fn fill_pointer(
        &mut self,
        nodes: &[FlatNode<JsonNodeKind, JsonField>],
        parents: &ParentTable,
        node: JsonNode,
        source: SourceText<'_>,
    ) -> PointerLookup {
        self.segments.clear();
        if self.segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
            self.segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
        }
        self.output.0.clear();
        if self.output.0.capacity() > SCRATCH_RETAIN_BYTES {
            self.output.0.shrink_to(SCRATCH_RETAIN_BYTES);
        }

        let mut cur = node;
        while cur.0 != 0_u32 {
            let Some(&slot) = parents.slots.get(schemas::u32_to_usize(cur.0)) else {
                return PointerLookup::Absent;
            };
            let parent = slot.parent;
            let Some(&parent_flat) = nodes.get(schemas::u32_to_usize(parent.0)) else {
                return PointerLookup::Absent;
            };
            match parent_flat.kind() {
                JsonNodeKind::JsonText => break,
                JsonNodeKind::Member => {}
                JsonNodeKind::Object => {
                    self.segments
                        .push(PointerSeg::Key(JsonNode(cur.0.saturating_add(1_u32))));
                }
                JsonNodeKind::Array => {
                    self.segments.push(PointerSeg::Index(slot.child_index));
                }
                JsonNodeKind::String
                | JsonNodeKind::EscapedString
                | JsonNodeKind::Number
                | JsonNodeKind::Boolean
                | JsonNodeKind::Null => {
                    return PointerLookup::Absent;
                }
            }
            cur = parent;
        }

        for &seg in self.segments.iter().rev() {
            match seg {
                PointerSeg::Index(index) => {
                    self.output.0.push('/');
                    let formatted = write!(self.output.0, "{}", index.0);
                    debug_assert!(formatted.is_ok(), "writing to String is infallible");
                }
                PointerSeg::Key(key_idx) => {
                    let Some(&key_flat) = nodes.get(schemas::u32_to_usize(key_idx.0)) else {
                        continue;
                    };
                    let inner = facts::string_inner_slice(key_flat, source);
                    match key_flat.kind().escape_state() {
                        JsonEscapeState::Plain => {
                            Self::push_rfc6901_segment(&mut self.output, inner);
                        }
                        JsonEscapeState::Escaped => {
                            self.key_buf.0.clear();
                            if self.key_buf.0.capacity() > SCRATCH_RETAIN_BYTES {
                                self.key_buf.0.shrink_to(SCRATCH_RETAIN_BYTES);
                            }
                            facts::decode_json_string_into(inner, &mut self.key_buf);
                            Self::push_rfc6901_segment(
                                &mut self.output,
                                JsonText(self.key_buf.0.as_str()),
                            );
                        }
                    }
                }
            }
        }
        PointerLookup::Found
    }
}
