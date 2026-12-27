//! Inherent operations for [`DraftNode`] and [`DraftTreeArena`].

use crate::tree::constants::node_index_to_usize;
use crate::tree::errors::{ParseError, TreeInvariantError};
use crate::tree::schema::{NO_NODE, NodeIndex, SourceOffset};
use crate::tree::types::{
    BufferCapacity, FlatTreeBuilder, LeafClass, NodeCount, SiblingLink, SourceSpan,
};

use super::flatten;
use super::types::{
    DraftAttachState, DraftEmitted, DraftFlattenFrame, DraftNode, DraftSpanFrame, DraftTreeArena,
};

impl<K, F, M> DraftNode<K, F, M>
where
    K: Copy,
    F: Copy,
    M: Copy,
{
    /// Language-specific AST production kind.
    #[must_use = "returns the draft node production kind"]
    #[inline]
    pub const fn kind(&self) -> K {
        self.kind
    }

    /// Incoming structural field role from the parent production.
    #[must_use = "returns the draft node incoming parent field"]
    #[inline]
    pub const fn field(&self) -> F {
        self.field
    }

    /// Language-specific per-node draft metadata.
    #[must_use = "returns the draft node metadata"]
    #[inline]
    pub const fn meta(&self) -> M {
        self.meta
    }

    /// Mutable access to language-specific per-node draft metadata.
    #[inline]
    pub const fn meta_mut(&mut self) -> &mut M {
        &mut self.meta
    }

    /// Inclusive UTF-8 start byte offset.
    #[must_use = "returns the inclusive start byte offset"]
    #[inline]
    pub const fn start(&self) -> SourceOffset {
        self.start
    }

    /// Exclusive UTF-8 end byte offset.
    #[must_use = "returns the exclusive end byte offset"]
    #[inline]
    pub const fn end(&self) -> SourceOffset {
        self.end
    }

    /// Half-open UTF-8 source byte span `[start, end)`.
    #[must_use = "returns the draft node byte span"]
    #[inline]
    pub const fn span(&self) -> SourceSpan {
        SourceSpan {
            start: self.start,
            end: self.end,
        }
    }

    /// First direct child link in O(1).
    #[must_use = "returns the first direct child link"]
    #[inline]
    pub fn first_child(&self) -> SiblingLink {
        SiblingLink::from(self.first_child)
    }

    /// Last direct child link in O(1).
    #[must_use = "returns the last direct child link"]
    #[inline]
    pub fn last_child(&self) -> SiblingLink {
        SiblingLink::from(self.last_child)
    }

    /// Next direct sibling link in O(1).
    #[must_use = "returns the next direct sibling link"]
    #[inline]
    pub fn next_sibling(&self) -> SiblingLink {
        SiblingLink::from(self.next_sibling)
    }

    /// Checked child-attachment state for cycle prevention.
    #[must_use = "returns whether this draft node is attached to a parent"]
    #[inline]
    pub const fn attach_state(&self) -> DraftAttachState {
        self.attached
    }

    /// Classify whether this draft node currently owns any direct children in O(1).
    #[must_use = "returns whether this draft node is a leaf or branch"]
    #[inline]
    pub const fn leaf_class(&self) -> LeafClass {
        if self.first_child == NO_NODE {
            LeafClass::Leaf
        } else {
            LeafClass::Branch
        }
    }

    /// Update the language-specific AST production kind in place.
    #[inline]
    pub const fn set_kind(&mut self, kind: K) {
        self.kind = kind;
    }

    /// Update the incoming structural field role in place.
    #[inline]
    pub const fn set_field(&mut self, field: F) {
        self.field = field;
    }

    /// Update the language-specific per-node metadata in place.
    #[inline]
    pub const fn set_meta(&mut self, meta: M) {
        self.meta = meta;
    }

    /// Update the inclusive start byte offset in place.
    #[inline]
    pub const fn set_start(&mut self, start: SourceOffset) {
        self.start = start;
    }

    /// Update the exclusive end byte offset in place.
    #[inline]
    pub const fn set_end(&mut self, end: SourceOffset) {
        self.end = end;
    }

    /// Update both start and end byte offsets in place.
    #[inline]
    pub const fn set_span(&mut self, span: SourceSpan) {
        self.start = span.start;
        self.end = span.end;
    }
}

/// Construct an out-of-bounds [`ParseError`] for draft index `index` against arena length `len`.
#[inline]
pub(super) const fn out_of_bounds(index: u32, len: usize) -> ParseError {
    ParseError::InvalidTree(TreeInvariantError::NodeOutOfBounds { index, len })
}

/// Construct a cycle/duplicate-link [`ParseError`] for `(parent, child)` against arena length `len`.
#[inline]
const fn invalid_link(parent: u32, child: u32, len: usize) -> ParseError {
    ParseError::InvalidTree(TreeInvariantError::InvalidSubtreeEnd {
        index: parent,
        subtree_end: child,
        node_count: len,
    })
}

/// Checked conversion of a raw `u32` draft index into `usize` within `0..len`.
#[inline]
pub(super) fn raw_index_to_usize(raw: u32, len: usize) -> Result<usize, ParseError> {
    match usize::try_from(raw) {
        Ok(pos) if pos < len => Ok(pos),
        Ok(_) | Err(_) => Err(out_of_bounds(raw, len)),
    }
}

impl<K, F, M> DraftTreeArena<K, F, M>
where
    K: Copy,
    F: Copy,
    M: Copy,
{
    /// Create an empty draft arena with zero initial heap allocations.
    #[must_use = "returns a fresh empty draft tree arena"]
    #[inline]
    pub const fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            flatten_stack: Vec::new(),
            span_stack: Vec::new(),
        }
    }

    /// Number of draft nodes allocated in the arena so far.
    #[must_use = "returns the allocated draft node count"]
    #[inline]
    pub fn node_count(&self) -> NodeCount {
        NodeCount::from(self.nodes.len())
    }

    /// Ensure the draft node vector has capacity for at least `min_capacity` elements.
    #[inline]
    pub fn reserve(&mut self, min_capacity: BufferCapacity) {
        let target = usize::from(min_capacity);
        if self.nodes.capacity() < target {
            self.nodes.reserve(target.saturating_sub(self.nodes.len()));
        }
    }

    /// Clear all draft nodes and internal stacks while retaining current capacities.
    #[inline]
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.flatten_stack.clear();
        self.span_stack.clear();
    }

    /// Clear and shrink the draft node buffer and transient traversal stacks to bounded caps.
    #[inline]
    pub fn release_scratch(&mut self, max_node_cap: BufferCapacity, max_stack_cap: BufferCapacity) {
        let node_limit = usize::from(max_node_cap);
        self.nodes.clear();
        if self.nodes.capacity() > node_limit {
            self.nodes.shrink_to(node_limit);
        }
        let stack_limit = usize::from(max_stack_cap);
        self.flatten_stack.clear();
        if self.flatten_stack.capacity() > stack_limit {
            self.flatten_stack.shrink_to(stack_limit);
        }
        self.span_stack.clear();
        if self.span_stack.capacity() > stack_limit {
            self.span_stack.shrink_to(stack_limit);
        }
    }

    /// Total retained element capacity across draft nodes, flattener stack, and span stack.
    #[must_use = "returns total retained draft arena element capacity"]
    #[inline]
    pub fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(
            self.nodes
                .capacity()
                .saturating_add(self.flatten_stack.capacity())
                .saturating_add(self.span_stack.capacity()),
        )
    }

    /// Current retained element capacity of the draft node vector alone.
    #[must_use = "returns retained draft node buffer capacity"]
    #[inline]
    pub fn retained_node_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.nodes.capacity())
    }

    /// Total retained heap bytes across draft nodes, flattener stack, and span stack.
    #[must_use = "returns retained draft arena heap capacity in bytes"]
    #[inline]
    pub fn retained_bytes(&self) -> usize {
        self.nodes
            .capacity()
            .saturating_mul(size_of::<DraftNode<K, F, M>>())
            .saturating_add(
                self.flatten_stack
                    .capacity()
                    .saturating_mul(size_of::<DraftFlattenFrame>()),
            )
            .saturating_add(
                self.span_stack
                    .capacity()
                    .saturating_mul(size_of::<DraftSpanFrame>()),
            )
    }

    /// Upper bound on retained heap bytes after [`Self::release_scratch`].
    #[must_use = "returns maximum retained draft arena bytes after scratch release"]
    #[inline]
    pub const fn max_retained_bytes(max_node_cap: usize, max_stack_cap: usize) -> usize {
        max_node_cap
            .saturating_mul(size_of::<DraftNode<K, F, M>>())
            .saturating_add(max_stack_cap.saturating_mul(size_of::<DraftFlattenFrame>()))
            .saturating_add(max_stack_cap.saturating_mul(size_of::<DraftSpanFrame>()))
    }

    /// Allocate one detached [`DraftNode`] and return its checked [`NodeIndex`].
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the arena reaches `NO_NODE` elements.
    #[inline]
    pub fn alloc(
        &mut self,
        kind: K,
        field: F,
        span: SourceSpan,
        meta: M,
    ) -> Result<NodeIndex, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        self.nodes.push(DraftNode {
            start: span.start,
            end: span.end,
            first_child: NO_NODE,
            last_child: NO_NODE,
            next_sibling: NO_NODE,
            kind,
            field,
            attached: DraftAttachState::Detached,
            meta,
        });
        Ok(index)
    }

    /// Checked read-only lookup of the draft node at `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get(&self, index: NodeIndex) -> Result<&DraftNode<K, F, M>, ParseError> {
        let len = self.nodes.len();
        let raw = u32::from(index);
        let Ok(pos) = node_index_to_usize(index) else {
            return Err(out_of_bounds(raw, len));
        };
        self.nodes.get(pos).ok_or_else(|| out_of_bounds(raw, len))
    }

    /// Checked mutable lookup of the draft node at `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get_mut(&mut self, index: NodeIndex) -> Result<&mut DraftNode<K, F, M>, ParseError> {
        let len = self.nodes.len();
        let raw = u32::from(index);
        let Ok(pos) = node_index_to_usize(index) else {
            return Err(out_of_bounds(raw, len));
        };
        self.nodes
            .get_mut(pos)
            .ok_or_else(|| out_of_bounds(raw, len))
    }

    /// Checked lookup of `index`'s recorded [`SourceSpan`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        Ok(self.get(index)?.span())
    }

    /// Widen `index`'s span so it covers `span` (never shrinking either edge).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn expand_span(&mut self, index: NodeIndex, span: SourceSpan) -> Result<(), ParseError> {
        let node = self.get_mut(index)?;
        if span.start < node.start {
            node.start = span.start;
        }
        if span.end > node.end {
            node.end = span.end;
        }
        Ok(())
    }

    /// Extend `index`'s exclusive end byte offset to at least `end` (never shrinking).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn expand_end(&mut self, index: NodeIndex, end: SourceOffset) -> Result<(), ParseError> {
        let node = self.get_mut(index)?;
        if end > node.end {
            node.end = end;
        }
        Ok(())
    }

    /// Append `child` to the tail of `parent`'s direct children in O(1), keeping `child`'s existing
    /// field, rejecting self-links and duplicate attachment, and widening `parent`'s span.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if any index is out of bounds, `parent == child`, or
    /// `child` is already attached to a parent.
    #[inline]
    pub fn append_child(&mut self, parent: NodeIndex, child: NodeIndex) -> Result<(), ParseError> {
        let existing_field = self.get(child)?.field;
        self.append_child_with_field(parent, child, existing_field)
    }

    /// Append `child` to the tail of `parent`'s direct children in O(1) with structural `field`,
    /// rejecting self-links and duplicate attachment, and widening `parent`'s span to cover `child`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if any index is out of bounds, `parent == child`, or
    /// `child` is already attached to a parent.
    pub fn append_child_with_field(
        &mut self,
        parent: NodeIndex,
        child: NodeIndex,
        field: F,
    ) -> Result<(), ParseError> {
        let len = self.nodes.len();
        let parent_raw = u32::from(parent);
        let child_raw = u32::from(child);
        if parent == child {
            return Err(invalid_link(parent_raw, child_raw, len));
        }
        let parent_pos = raw_index_to_usize(parent_raw, len)?;
        let child_pos = raw_index_to_usize(child_raw, len)?;
        let cnode = self
            .nodes
            .get_mut(child_pos)
            .ok_or_else(|| out_of_bounds(child_raw, len))?;
        if cnode.attached == DraftAttachState::Attached {
            return Err(invalid_link(parent_raw, child_raw, len));
        }
        cnode.field = field;
        cnode.next_sibling = NO_NODE;
        cnode.attached = DraftAttachState::Attached;
        let (child_start, child_end) = (cnode.start, cnode.end);

        let pnode = self
            .nodes
            .get_mut(parent_pos)
            .ok_or_else(|| out_of_bounds(parent_raw, len))?;
        if child_start < pnode.start {
            pnode.start = child_start;
        }
        if child_end > pnode.end {
            pnode.end = child_end;
        }
        let prev_tail = pnode.last_child;
        if pnode.first_child == NO_NODE {
            pnode.first_child = child_raw;
        }
        pnode.last_child = child_raw;

        if prev_tail != NO_NODE {
            if prev_tail == child_raw {
                return Err(invalid_link(parent_raw, child_raw, len));
            }
            let tail_pos = raw_index_to_usize(prev_tail, len)?;
            let tail = self
                .nodes
                .get_mut(tail_pos)
                .ok_or_else(|| out_of_bounds(prev_tail, len))?;
            tail.next_sibling = child_raw;
        }
        Ok(())
    }

    /// Detach and return the first direct child of `parent` in O(1), marking it [`DraftAttachState::Detached`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `parent` or its first child index is out of bounds.
    pub fn detach_first_child(&mut self, parent: NodeIndex) -> Result<SiblingLink, ParseError> {
        let len = self.nodes.len();
        let parent_raw = u32::from(parent);
        let parent_pos = raw_index_to_usize(parent_raw, len)?;
        let first_raw = self
            .nodes
            .get(parent_pos)
            .ok_or_else(|| out_of_bounds(parent_raw, len))?
            .first_child;
        if first_raw == NO_NODE {
            return Ok(SiblingLink::None);
        }
        let first_pos = raw_index_to_usize(first_raw, len)?;
        let child = self
            .nodes
            .get_mut(first_pos)
            .ok_or_else(|| out_of_bounds(first_raw, len))?;
        let next_raw = child.next_sibling;
        child.next_sibling = NO_NODE;
        child.attached = DraftAttachState::Detached;
        if let Some(pnode) = self.nodes.get_mut(parent_pos) {
            pnode.first_child = next_raw;
            if next_raw == NO_NODE {
                pnode.last_child = NO_NODE;
            }
        }
        Ok(SiblingLink::Node(NodeIndex::try_from(first_raw)?))
    }

    /// Detach and return the last direct child of `parent`, marking it [`DraftAttachState::Detached`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `parent` or any child link is out of bounds.
    pub fn detach_last_child(&mut self, parent: NodeIndex) -> Result<SiblingLink, ParseError> {
        let len = self.nodes.len();
        let parent_raw = u32::from(parent);
        let parent_pos = raw_index_to_usize(parent_raw, len)?;
        let first_raw = self
            .nodes
            .get(parent_pos)
            .ok_or_else(|| out_of_bounds(parent_raw, len))?
            .first_child;
        if first_raw == NO_NODE {
            return Ok(SiblingLink::None);
        }
        let mut prev_raw = NO_NODE;
        let mut cur_raw = first_raw;
        loop {
            let cur_pos = raw_index_to_usize(cur_raw, len)?;
            let next_raw = self
                .nodes
                .get(cur_pos)
                .ok_or_else(|| out_of_bounds(cur_raw, len))?
                .next_sibling;
            if next_raw == NO_NODE {
                break;
            }
            prev_raw = cur_raw;
            cur_raw = next_raw;
        }
        let cur_pos = raw_index_to_usize(cur_raw, len)?;
        if let Some(child) = self.nodes.get_mut(cur_pos) {
            child.next_sibling = NO_NODE;
            child.attached = DraftAttachState::Detached;
        }
        if prev_raw == NO_NODE {
            if let Some(pnode) = self.nodes.get_mut(parent_pos) {
                pnode.first_child = NO_NODE;
                pnode.last_child = NO_NODE;
            }
        } else {
            let prev_pos = raw_index_to_usize(prev_raw, len)?;
            if let Some(prev) = self.nodes.get_mut(prev_pos) {
                prev.next_sibling = NO_NODE;
            }
            if let Some(pnode) = self.nodes.get_mut(parent_pos) {
                pnode.last_child = prev_raw;
            }
        }
        Ok(SiblingLink::Node(NodeIndex::try_from(cur_raw)?))
    }

    /// Strictly iterative O(1)-call-stack bottom-up span propagation widening every non-root
    /// ancestor in `root`'s tree to cover all of its descendants.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] if `root` is absent, or [`ParseError::InvalidTree`]
    /// if any child index is out of bounds.
    #[inline]
    pub fn propagate_spans(&mut self, root: NodeIndex) -> Result<(), ParseError> {
        flatten::propagate_spans(self, root)
    }

    /// Flatten the draft tree rooted at `root` directly into `builder` in strictly iterative preorder.
    ///
    /// # Errors
    /// Returns [`ParseError`] if `root` is absent, any link is out of bounds, or `builder` rejects an index.
    #[inline]
    pub fn flatten_into(
        &mut self,
        root: NodeIndex,
        builder: &mut FlatTreeBuilder<K, F>,
    ) -> Result<(), ParseError> {
        flatten::flatten_into_with(self, root, builder, |emitted| {
            debug_assert!(
                emitted.flat_index >= emitted.parent_index,
                "emitted preorder index must not precede parent"
            );
            Ok(())
        })
    }

    /// Flatten the draft tree rooted at `root` directly into `builder` in strictly iterative preorder,
    /// invoking `on_emit` once per emitted node in exact preorder.
    ///
    /// # Errors
    /// Returns `E` if `root` is absent, any draft index is out of bounds, `builder` fails, or `on_emit` fails.
    #[inline]
    pub fn flatten_into_with<E>(
        &mut self,
        root: NodeIndex,
        builder: &mut FlatTreeBuilder<K, F>,
        on_emit: impl FnMut(DraftEmitted<'_, K, F, M>) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<ParseError>,
    {
        flatten::flatten_into_with(self, root, builder, on_emit)
    }
}
