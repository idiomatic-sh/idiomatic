//! Lazy O(N) parent-indexed, O(depth) zero-alloc RFC 6901 JSON Pointer (`QualifiedName`) resolver.

use super::super::constants::{
    PARENT_STACK_INIT_CAP, SCRATCH_RETAIN_BYTES, SCRATCH_RETAIN_SEGMENTS,
};
use super::super::schemas;
use super::super::types::{JsonNode, SourceText};
use super::facts;
use core::cell::RefCell;
use core::fmt::Write as _;
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonEscapeState, JsonField, JsonNodeKind};

/// Parent index and positional child index stored lazily only when `QualifiedName` is queried.
#[derive(Clone, Copy)]
struct ParentSlot {
    /// Preorder index of the direct parent node (`0` for root).
    parent: u32,
    /// Zero-based positional index among the parent's direct children.
    child_index: u32,
}

/// Active container frame tracked during the single linear O(N) [`ParentTable::build`] scan.
#[derive(Clone, Copy)]
struct OpenParent {
    /// Preorder index of this ancestor node.
    node_idx: u32,
    /// Exclusive preorder end index of this ancestor's subtree.
    subtree_end: u32,
    /// Count of direct children attached to this ancestor so far.
    child_count: u32,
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
            let idx = schemas::usize_to_u32(raw_idx);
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
                top.child_count = pos.saturating_add(1_u32);
                (top.node_idx, pos)
            } else {
                (0_u32, 0_u32)
            };
            slots.push(ParentSlot {
                parent,
                child_index,
            });
            let end_idx = u32::from(flat.subtree_end());
            if end_idx > idx.saturating_add(1_u32) {
                stack.push(OpenParent {
                    node_idx: idx,
                    subtree_end: end_idx,
                    child_count: 0_u32,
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
    Key(u32),
    /// Zero-based array element index.
    Index(u32),
}

/// Reusable scratch buffers for zero-alloc per-node RFC 6901 pointer materialization.
pub(in super::super) struct PointerScratch {
    /// Bottom-up segments from target node to root, formatted in reverse.
    segments: Vec<PointerSeg>,
    /// Reusable buffer for decoding escaped member keys.
    key_buf: String,
    /// Reusable formatted RFC 6901 pointer output buffer.
    output: String,
}

impl PointerScratch {
    /// Construct an empty reusable pointer scratch set.
    pub(in super::super) const fn empty() -> Self {
        Self {
            segments: Vec::new(),
            key_buf: String::new(),
            output: String::new(),
        }
    }

    /// Escape one reference token per RFC 6901 §3 (`~` -> `~0`, `/` -> `~1`) into `output`.
    fn push_rfc6901_segment(output: &mut String, token: &str) {
        output.push('/');
        let mut needs_escape = false;
        for &byte in token.as_bytes() {
            if byte == b'~' || byte == b'/' {
                needs_escape = true;
                break;
            }
        }
        if !needs_escape {
            output.push_str(token);
            return;
        }
        for ch in token.chars() {
            match ch {
                '~' => output.push_str("~0"),
                '/' => output.push_str("~1"),
                other => output.push(other),
            }
        }
    }

    /// Populate `self.output` with the RFC 6901 JSON Pointer for `node`.
    fn fill_pointer(
        &mut self,
        nodes: &[FlatNode<JsonNodeKind, JsonField>],
        parents: &ParentTable,
        node: JsonNode,
        source: SourceText<'_>,
    ) -> PointerLookup<()> {
        self.segments.clear();
        if self.segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
            self.segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
        }
        self.output.clear();
        if self.output.capacity() > SCRATCH_RETAIN_BYTES {
            self.output.shrink_to(SCRATCH_RETAIN_BYTES);
        }

        let mut cur = node.0;
        while cur != 0_u32 {
            let Some(&slot) = parents.slots.get(schemas::u32_to_usize(cur)) else {
                return PointerLookup::Absent;
            };
            let parent = slot.parent;
            let Some(&parent_flat) = nodes.get(schemas::u32_to_usize(parent)) else {
                return PointerLookup::Absent;
            };
            match parent_flat.kind() {
                JsonNodeKind::JsonText => break,
                JsonNodeKind::Member => {}
                JsonNodeKind::Object => {
                    self.segments
                        .push(PointerSeg::Key(cur.saturating_add(1_u32)));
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
                    self.output.push('/');
                    let formatted = write!(self.output, "{index}");
                    debug_assert!(formatted.is_ok(), "writing to String is infallible");
                }
                PointerSeg::Key(key_idx) => {
                    let Some(&key_flat) = nodes.get(schemas::u32_to_usize(key_idx)) else {
                        continue;
                    };
                    let inner = facts::string_inner_slice(key_flat, source);
                    match key_flat.kind().escape_state() {
                        JsonEscapeState::Plain => {
                            Self::push_rfc6901_segment(&mut self.output, inner);
                        }
                        JsonEscapeState::Escaped => {
                            self.key_buf.clear();
                            if self.key_buf.capacity() > SCRATCH_RETAIN_BYTES {
                                self.key_buf.shrink_to(SCRATCH_RETAIN_BYTES);
                            }
                            facts::decode_json_string_into(inner, &mut self.key_buf);
                            Self::push_rfc6901_segment(&mut self.output, self.key_buf.as_str());
                        }
                    }
                }
            }
        }
        PointerLookup::Found(())
    }
}

/// Outcome of resolving a single node's RFC 6901 JSON Pointer.
pub(in super::super) enum PointerLookup<T> {
    /// Target node was found with this RFC 6901 pointer result.
    Found(T),
    /// Target node index does not exist in the flat node array.
    Absent,
}

/// Cap reusable pointer scratch allocations and restore into `scratch` if larger than current slot.
fn restore_pointer_scratch(mut local: PointerScratch, scratch: &RefCell<PointerScratch>) {
    if local.output.capacity() > SCRATCH_RETAIN_BYTES {
        local.output.clear();
        local.output.shrink_to(SCRATCH_RETAIN_BYTES);
    }
    if local.key_buf.capacity() > SCRATCH_RETAIN_BYTES {
        local.key_buf.clear();
        local.key_buf.shrink_to(SCRATCH_RETAIN_BYTES);
    }
    if local.segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
        local.segments.clear();
        local.segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
    }
    let mut slot = scratch.borrow_mut();
    if local.output.capacity() >= slot.output.capacity() {
        *slot = local;
    }
}

/// Materialize the exact RFC 6901 JSON Pointer for `node` into reusable scratch without holding a `RefCell` borrow across `inspect`.
#[inline]
pub(in super::super) fn with_pointer<R>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    parents: &ParentTable,
    node: JsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<PointerScratch>,
    inspect: impl FnOnce(&str) -> R,
) -> PointerLookup<R> {
    if nodes.get(schemas::u32_to_usize(node.0)).is_none() {
        return PointerLookup::Absent;
    }
    if node.0 == 0_u32 {
        return PointerLookup::Found(inspect(""));
    }

    let mut local = {
        let mut slot = scratch.borrow_mut();
        core::mem::replace(&mut *slot, PointerScratch::empty())
    };
    let outcome = match local.fill_pointer(nodes, parents, node, source) {
        PointerLookup::Found(()) => PointerLookup::Found(inspect(local.output.as_str())),
        PointerLookup::Absent => PointerLookup::Absent,
    };
    restore_pointer_scratch(local, scratch);
    outcome
}
