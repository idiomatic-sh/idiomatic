//! Inherent operations for [`ArenaDraftNode`] and [`DraftTreeArena`].

use crate::tree::constants as tree_constants;
use crate::tree::errors::ParseError;
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{
    BufferCapacity, FlatTreeBuilder, LeafClass, NodeCount, SiblingLink, SourceSpan,
};

use super::flatten::{self, NO_DRAFT_LINK};
use super::types::{
    ArenaDraftNode, DraftAttachState, DraftEmitted, DraftFlattenFrame, DraftFlattenStep, DraftLink,
    DraftTreeArena,
};

impl<K, F, M> ArenaDraftNode<K, F, M>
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
        SiblingLink::from(u32::from(self.first_child))
    }

    /// Last direct child link in O(1).
    #[must_use = "returns the last direct child link"]
    #[inline]
    pub fn last_child(&self) -> SiblingLink {
        SiblingLink::from(u32::from(self.last_child))
    }

    /// Next direct sibling link in O(1).
    #[must_use = "returns the next direct sibling link"]
    #[inline]
    pub fn next_sibling(&self) -> SiblingLink {
        SiblingLink::from(u32::from(self.next_sibling))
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
        if self.first_child.0 == NO_DRAFT_LINK.0 {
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
            pending_root: NO_DRAFT_LINK,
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
        self.pending_root = NO_DRAFT_LINK;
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

    /// Current retained element capacity of the iterative flattener stack.
    #[must_use = "returns retained flattener stack capacity"]
    #[inline]
    pub fn retained_flatten_stack_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.flatten_stack.capacity())
    }

    /// Current retained element capacity of the iterative span-propagation stack.
    #[must_use = "returns retained span stack capacity"]
    #[inline]
    pub fn retained_span_stack_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.span_stack.capacity())
    }

    /// Allocate one detached [`ArenaDraftNode`] and return its checked [`NodeIndex`].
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
        self.nodes.push(ArenaDraftNode {
            start: span.start,
            end: span.end,
            first_child: NO_DRAFT_LINK,
            last_child: NO_DRAFT_LINK,
            next_sibling: NO_DRAFT_LINK,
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
    /// Returns [`ParseError::InvalidTree`] with [`crate::TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get(&self, index: NodeIndex) -> Result<&ArenaDraftNode<K, F, M>, ParseError> {
        let len = NodeCount::from(self.nodes.len());
        let raw = DraftLink::from(u32::from(index));
        let Ok(pos) = tree_constants::node_index_to_usize(index) else {
            return Err(flatten::out_of_bounds(raw, len));
        };
        self.nodes
            .get(pos)
            .ok_or_else(|| flatten::out_of_bounds(raw, len))
    }

    /// Checked mutable lookup of the draft node at `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`crate::TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get_mut(
        &mut self,
        index: NodeIndex,
    ) -> Result<&mut ArenaDraftNode<K, F, M>, ParseError> {
        let len = NodeCount::from(self.nodes.len());
        let raw = DraftLink::from(u32::from(index));
        let Ok(pos) = tree_constants::node_index_to_usize(index) else {
            return Err(flatten::out_of_bounds(raw, len));
        };
        self.nodes
            .get_mut(pos)
            .ok_or_else(|| flatten::out_of_bounds(raw, len))
    }

    /// Checked lookup of `index`'s recorded [`SourceSpan`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`crate::TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        Ok(self.get(index)?.span())
    }

    /// Widen `index`'s span so it covers `span` (never shrinking either edge).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`crate::TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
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
    /// Returns [`ParseError::InvalidTree`] with [`crate::TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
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
        let len = NodeCount::from(self.nodes.len());
        let parent_link = DraftLink::from(u32::from(parent));
        let child_link = DraftLink::from(u32::from(child));
        if parent == child {
            return Err(flatten::invalid_link(parent_link, child_link, len));
        }
        let parent_slot = flatten::raw_index_to_slot(parent_link, len)?;
        let child_slot = flatten::raw_index_to_slot(child_link, len)?;
        let cnode = self
            .nodes
            .get_mut(usize::from(child_slot))
            .ok_or_else(|| flatten::out_of_bounds(child_link, len))?;
        if cnode.attached == DraftAttachState::Attached {
            return Err(flatten::invalid_link(parent_link, child_link, len));
        }
        cnode.field = field;
        cnode.next_sibling = NO_DRAFT_LINK;
        cnode.attached = DraftAttachState::Attached;
        let (child_start, child_end) = (cnode.start, cnode.end);

        let pnode = self
            .nodes
            .get_mut(usize::from(parent_slot))
            .ok_or_else(|| flatten::out_of_bounds(parent_link, len))?;
        if child_start < pnode.start {
            pnode.start = child_start;
        }
        if child_end > pnode.end {
            pnode.end = child_end;
        }
        let prev_tail = pnode.last_child;
        if pnode.first_child == NO_DRAFT_LINK {
            pnode.first_child = child_link;
        }
        pnode.last_child = child_link;

        if prev_tail != NO_DRAFT_LINK {
            if prev_tail == child_link {
                return Err(flatten::invalid_link(parent_link, child_link, len));
            }
            let tail_slot = flatten::raw_index_to_slot(prev_tail, len)?;
            let tail = self
                .nodes
                .get_mut(usize::from(tail_slot))
                .ok_or_else(|| flatten::out_of_bounds(prev_tail, len))?;
            tail.next_sibling = child_link;
        }
        Ok(())
    }

    /// Detach and return the first direct child of `parent` in O(1), marking it [`DraftAttachState::Detached`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `parent` or its first child index is out of bounds.
    pub fn detach_first_child(&mut self, parent: NodeIndex) -> Result<SiblingLink, ParseError> {
        let len = NodeCount::from(self.nodes.len());
        let parent_link = DraftLink::from(u32::from(parent));
        let parent_slot = flatten::raw_index_to_slot(parent_link, len)?;
        let first_link = self
            .nodes
            .get(usize::from(parent_slot))
            .ok_or_else(|| flatten::out_of_bounds(parent_link, len))?
            .first_child;
        if first_link == NO_DRAFT_LINK {
            return Ok(SiblingLink::None);
        }
        let first_slot = flatten::raw_index_to_slot(first_link, len)?;
        let child = self
            .nodes
            .get_mut(usize::from(first_slot))
            .ok_or_else(|| flatten::out_of_bounds(first_link, len))?;
        let next_link = child.next_sibling;
        child.next_sibling = NO_DRAFT_LINK;
        child.attached = DraftAttachState::Detached;
        if let Some(pnode) = self.nodes.get_mut(usize::from(parent_slot)) {
            pnode.first_child = next_link;
            if next_link == NO_DRAFT_LINK {
                pnode.last_child = NO_DRAFT_LINK;
            }
        }
        Ok(SiblingLink::Node(NodeIndex::try_from(u32::from(
            first_link,
        ))?))
    }

    /// Detach and return the last direct child of `parent`, marking it [`DraftAttachState::Detached`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `parent` or any child link is out of bounds.
    pub fn detach_last_child(&mut self, parent: NodeIndex) -> Result<SiblingLink, ParseError> {
        let len = NodeCount::from(self.nodes.len());
        let parent_link = DraftLink::from(u32::from(parent));
        let parent_slot = flatten::raw_index_to_slot(parent_link, len)?;
        let first_link = self
            .nodes
            .get(usize::from(parent_slot))
            .ok_or_else(|| flatten::out_of_bounds(parent_link, len))?
            .first_child;
        if first_link == NO_DRAFT_LINK {
            return Ok(SiblingLink::None);
        }
        let mut prev_link = NO_DRAFT_LINK;
        let mut cur_link = first_link;
        loop {
            let cur_slot = flatten::raw_index_to_slot(cur_link, len)?;
            let next_link = self
                .nodes
                .get(usize::from(cur_slot))
                .ok_or_else(|| flatten::out_of_bounds(cur_link, len))?
                .next_sibling;
            if next_link == NO_DRAFT_LINK {
                break;
            }
            prev_link = cur_link;
            cur_link = next_link;
        }
        let cur_slot = flatten::raw_index_to_slot(cur_link, len)?;
        if let Some(child) = self.nodes.get_mut(usize::from(cur_slot)) {
            child.next_sibling = NO_DRAFT_LINK;
            child.attached = DraftAttachState::Detached;
        }
        if prev_link == NO_DRAFT_LINK {
            if let Some(pnode) = self.nodes.get_mut(usize::from(parent_slot)) {
                pnode.first_child = NO_DRAFT_LINK;
                pnode.last_child = NO_DRAFT_LINK;
            }
        } else {
            let prev_slot = flatten::raw_index_to_slot(prev_link, len)?;
            if let Some(prev) = self.nodes.get_mut(usize::from(prev_slot)) {
                prev.next_sibling = NO_DRAFT_LINK;
            }
            if let Some(pnode) = self.nodes.get_mut(usize::from(parent_slot)) {
                pnode.last_child = prev_link;
            }
        }
        Ok(SiblingLink::Node(NodeIndex::try_from(u32::from(cur_link))?))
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

    /// Initialize strictly iterative preorder flattening starting at `root`.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] if `root` is absent from the arena.
    #[inline]
    pub fn begin_flatten(&mut self, root: NodeIndex) -> Result<(), ParseError> {
        flatten::begin_flatten(self, root)
    }

    /// Emit the next preorder node into `builder`, or close all remaining open branch frames and
    /// return [`DraftFlattenStep::Done`].
    ///
    /// # Errors
    /// Returns [`ParseError`] if any draft index is out of bounds or `builder` rejects an operation.
    #[inline]
    pub fn step_flatten(
        &mut self,
        builder: &mut FlatTreeBuilder<K, F>,
    ) -> Result<DraftFlattenStep<K, F, M>, ParseError> {
        let len = NodeCount::from(self.nodes.len());
        if self.pending_root != NO_DRAFT_LINK {
            let root_link = self.pending_root;
            self.pending_root = NO_DRAFT_LINK;
            let root_index = NodeIndex::try_from(u32::from(root_link))?;
            let Ok(root_slot) = flatten::raw_index_to_slot(root_link, len) else {
                return Err(ParseError::EmptyTree);
            };
            let Some(&root_node) = self.nodes.get(usize::from(root_slot)) else {
                return Err(ParseError::EmptyTree);
            };
            if root_node.first_child == NO_DRAFT_LINK {
                let root_flat =
                    builder.push_leaf(root_node.kind, root_node.field, root_node.span())?;
                return Ok(DraftFlattenStep::Emitted(DraftEmitted {
                    flat_index: root_flat,
                    parent_index: root_flat,
                    draft_index: root_index,
                    node: root_node,
                }));
            }
            let root_handle =
                builder.open_node(root_node.kind, root_node.field, root_node.start)?;
            self.flatten_stack.push(DraftFlattenFrame {
                handle: root_handle,
                end: root_node.end,
                next_child: root_node.first_child,
            });
            return Ok(DraftFlattenStep::Emitted(DraftEmitted {
                flat_index: root_handle.index(),
                parent_index: root_handle.index(),
                draft_index: root_index,
                node: root_node,
            }));
        }

        while let Some(top) = self.flatten_stack.last_mut() {
            let child_link = top.next_child;
            if child_link == NO_DRAFT_LINK {
                let done_handle = top.handle;
                let done_end = top.end;
                match self.flatten_stack.pop() {
                    Some(_) | None => {}
                }
                let closed = builder.close_node(done_handle, done_end)?;
                debug_assert_eq!(
                    closed,
                    done_handle.index(),
                    "closing a branch node must return its opened preorder index"
                );
                continue;
            }
            let child_slot = flatten::raw_index_to_slot(child_link, len)?;
            let &child = self
                .nodes
                .get(usize::from(child_slot))
                .ok_or_else(|| flatten::out_of_bounds(child_link, len))?;
            let child_draft_index = NodeIndex::try_from(u32::from(child_link))?;
            let parent_flat_index = top.handle.index();
            top.next_child = child.next_sibling;

            if child.first_child == NO_DRAFT_LINK {
                let leaf_flat = builder.push_leaf(child.kind, child.field, child.span())?;
                return Ok(DraftFlattenStep::Emitted(DraftEmitted {
                    flat_index: leaf_flat,
                    parent_index: parent_flat_index,
                    draft_index: child_draft_index,
                    node: child,
                }));
            }
            let child_handle = builder.open_node(child.kind, child.field, child.start)?;
            self.flatten_stack.push(DraftFlattenFrame {
                handle: child_handle,
                end: child.end,
                next_child: child.first_child,
            });
            return Ok(DraftFlattenStep::Emitted(DraftEmitted {
                flat_index: child_handle.index(),
                parent_index: parent_flat_index,
                draft_index: child_draft_index,
                node: child,
            }));
        }

        Ok(DraftFlattenStep::Done)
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
        self.begin_flatten(root)?;
        let len = NodeCount::from(self.nodes.len());
        let root_link = self.pending_root;
        self.pending_root = NO_DRAFT_LINK;
        let Ok(root_slot) = flatten::raw_index_to_slot(root_link, len) else {
            return Err(ParseError::EmptyTree);
        };
        let Some(&root_node) = self.nodes.get(usize::from(root_slot)) else {
            return Err(ParseError::EmptyTree);
        };
        if root_node.first_child == NO_DRAFT_LINK {
            let root_flat = builder.push_leaf(root_node.kind, root_node.field, root_node.span())?;
            debug_assert_eq!(
                root_flat,
                NodeIndex::ROOT,
                "single-leaf root node must land at NodeIndex::ROOT"
            );
            return Ok(());
        }
        let root_handle = builder.open_node(root_node.kind, root_node.field, root_node.start)?;
        self.flatten_stack.push(DraftFlattenFrame {
            handle: root_handle,
            end: root_node.end,
            next_child: root_node.first_child,
        });
        while let Some(top) = self.flatten_stack.last_mut() {
            let child_link = top.next_child;
            if child_link == NO_DRAFT_LINK {
                let done_handle = top.handle;
                let done_end = top.end;
                match self.flatten_stack.pop() {
                    Some(_) | None => {}
                }
                let closed = builder.close_node(done_handle, done_end)?;
                debug_assert_eq!(
                    closed,
                    done_handle.index(),
                    "closing a branch node must return its opened preorder index"
                );
                continue;
            }
            let child_slot = flatten::raw_index_to_slot(child_link, len)?;
            let &child = self
                .nodes
                .get(usize::from(child_slot))
                .ok_or_else(|| flatten::out_of_bounds(child_link, len))?;
            top.next_child = child.next_sibling;
            if child.first_child == NO_DRAFT_LINK {
                let leaf_flat = builder.push_leaf(child.kind, child.field, child.span())?;
                debug_assert!(
                    leaf_flat >= top.handle.index(),
                    "emitted leaf index must not precede its enclosing branch"
                );
            } else {
                let child_handle = builder.open_node(child.kind, child.field, child.start)?;
                self.flatten_stack.push(DraftFlattenFrame {
                    handle: child_handle,
                    end: child.end,
                    next_child: child.first_child,
                });
            }
        }
        Ok(())
    }
}
