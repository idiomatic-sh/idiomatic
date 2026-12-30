//! Incremental O(1)-stack flat preorder tree builder with O(1) sibling linking and bounded retention.

use super::constants;
use super::errors::{ParseError, TreeInvariantError};
use super::schema::{
    DEFAULT_WALK_STACK_CAPACITY, GENTLE_GROWTH_DIVISOR, GENTLE_GROWTH_THRESHOLD, NodeIndex,
    SourceOffset,
};
use super::types::{
    BufferCapacity, BuilderOpenFrame, FlatNode, FlatTree, FlatTreeBuilder, NodeCount,
    OpenNodeHandle, ParserSource, SiblingLink, SiblingPosition, SourceSpan, ValidatedFlatTree,
};

/// Popped builder frame location and finalized exclusive subtree end index.
#[derive(Clone, Copy, Debug)]
struct PoppedFrame {
    /// Slice slot of the closed branch node.
    pos: NodeCount,
    /// Exclusive preorder index marking the end of the closed node's subtree.
    subtree_end: NodeIndex,
}

impl<K, F> FlatTreeBuilder<K, F>
where
    K: Copy,
    F: Copy,
{
    /// Create an empty builder with zero initial heap allocations.
    #[must_use = "returns a fresh empty flat tree builder"]
    #[inline]
    pub const fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            frames: Vec::new(),
            last_root: SiblingLink::None,
        }
    }

    /// Create an empty builder with pre-reserved node and open-frame capacities.
    #[must_use = "returns a pre-reserved flat tree builder"]
    #[inline]
    pub fn with_capacity(node_cap: BufferCapacity, frame_cap: BufferCapacity) -> Self {
        Self {
            nodes: Vec::with_capacity(usize::from(node_cap)),
            frames: Vec::with_capacity(usize::from(frame_cap)),
            last_root: SiblingLink::None,
        }
    }

    /// Clear all nodes and open frames, shrinking retained capacities to the supplied bounds.
    #[inline]
    pub fn reset(&mut self, max_node_cap: BufferCapacity, max_frame_cap: BufferCapacity) {
        let node_limit = usize::from(max_node_cap);
        self.nodes.clear();
        if self.nodes.capacity() > node_limit {
            self.nodes.shrink_to(node_limit);
        }
        let frame_limit = usize::from(max_frame_cap);
        self.frames.clear();
        if self.frames.capacity() > frame_limit {
            self.frames.shrink_to(frame_limit);
        }
        self.last_root = SiblingLink::None;
    }

    /// Ensure the internal node buffer has capacity for at least `min_capacity` nodes.
    #[inline]
    pub fn reserve_nodes(&mut self, min_capacity: BufferCapacity) {
        let target = usize::from(min_capacity);
        if self.nodes.capacity() < target {
            self.nodes.reserve(target.saturating_sub(self.nodes.len()));
        }
    }

    /// Ensure exact capacity for at least `min_capacity` nodes without 2x over-allocation.
    #[inline]
    pub fn reserve_nodes_exact(&mut self, min_capacity: BufferCapacity) {
        let target = usize::from(min_capacity);
        if self.nodes.capacity() < target {
            self.nodes
                .reserve_exact(target.saturating_sub(self.nodes.len()));
        }
    }

    /// Grow the internal node buffer gently (+25%) above [`GENTLE_GROWTH_THRESHOLD`] to avoid 2x peak RSS overshoot.
    #[cold]
    #[inline(never)]
    fn grow_nodes_gentle(&mut self) {
        let cap = self.nodes.capacity();
        if cap >= GENTLE_GROWTH_THRESHOLD {
            let extra = (cap / GENTLE_GROWTH_DIVISOR).max(GENTLE_GROWTH_THRESHOLD);
            self.nodes.reserve_exact(extra);
        }
    }

    /// Total retained element capacity across both internal node and open-frame buffers.
    #[must_use = "returns the total retained flat-node and open-frame buffer capacity"]
    #[inline]
    pub fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity(self.nodes.capacity().saturating_add(self.frames.capacity()))
    }

    /// Current retained flat-node buffer capacity in elements.
    #[must_use = "returns the retained flat-node buffer capacity"]
    #[inline]
    pub fn retained_node_capacity(&self) -> BufferCapacity {
        BufferCapacity(self.nodes.capacity())
    }

    /// Current retained open-frame stack capacity in elements.
    #[must_use = "returns the retained open-frame buffer capacity"]
    #[inline]
    pub fn retained_frame_capacity(&self) -> BufferCapacity {
        BufferCapacity(self.frames.capacity())
    }

    /// Total number of nodes pushed into the builder so far.
    #[must_use = "returns the number of nodes pushed into the builder"]
    #[inline]
    pub fn node_count(&self) -> NodeCount {
        NodeCount(self.nodes.len())
    }

    /// Checked preorder [`NodeIndex`] that will be assigned to the next pushed node.
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the current node count reached `NO_NODE`.
    #[inline]
    pub fn next_index(&self) -> Result<NodeIndex, ParseError> {
        NodeIndex::try_from(self.nodes.len())
    }

    /// Borrow all nodes pushed into the builder so far.
    #[must_use = "returns the slice of nodes emitted so far"]
    #[inline]
    pub fn nodes(&self) -> &[FlatNode<K, F>] {
        self.nodes.as_slice()
    }

    /// Borrow all nodes pushed so far as an unvalidated [`FlatTree`] view.
    #[must_use = "returns the flat tree view over emitted nodes"]
    #[inline]
    pub fn as_tree(&self) -> FlatTree<'_, K, F> {
        FlatTree::from_slice(self.nodes.as_slice())
    }

    /// Construct an out-of-bounds [`ParseError`] for `index`.
    #[inline]
    fn out_of_bounds(&self, index: NodeIndex) -> ParseError {
        ParseError::InvalidTree(TreeInvariantError::NodeOutOfBounds {
            index: u32::from(index),
            len: self.nodes.len(),
        })
    }

    /// Checked O(1) read-only lookup of an already-pushed flat node by preorder `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get_node(&self, index: NodeIndex) -> Result<&FlatNode<K, F>, ParseError> {
        let Ok(pos) = constants::node_index_to_usize(index) else {
            return Err(self.out_of_bounds(index));
        };
        self.nodes.get(pos).ok_or_else(|| self.out_of_bounds(index))
    }

    /// Checked O(1) lookup of the recorded [`SourceSpan`] of an already-pushed node.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn node_span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        Ok(self.get_node(index)?.span())
    }

    /// Update the production `kind` of an open branch node in O(1) without affecting tree links.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `handle` is invalid.
    #[inline]
    pub fn set_open_kind(&mut self, handle: OpenNodeHandle, kind: K) -> Result<(), ParseError> {
        let pos = constants::node_index_to_usize(handle.index)?;
        let Some(node) = self.nodes.get_mut(pos) else {
            return Err(self.out_of_bounds(handle.index));
        };
        node.kind = kind;
        Ok(())
    }

    /// Update the [`SourceSpan`] (`start` and `end`) of an open branch node in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `handle` is invalid.
    #[inline]
    pub fn update_open_span(
        &mut self,
        handle: OpenNodeHandle,
        span: SourceSpan,
    ) -> Result<(), ParseError> {
        let pos = constants::node_index_to_usize(handle.index)?;
        let Some(node) = self.nodes.get_mut(pos) else {
            return Err(self.out_of_bounds(handle.index));
        };
        node.start = span.start;
        node.end = span.end;
        Ok(())
    }

    /// Extend the exclusive `end` byte offset of an already-pushed node in O(1) (never shrinking).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`TreeInvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn extend_node_end(
        &mut self,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError> {
        let pos = constants::node_index_to_usize(index)?;
        let Some(node) = self.nodes.get_mut(pos) else {
            return Err(self.out_of_bounds(index));
        };
        if end > node.end {
            node.end = end;
        }
        Ok(())
    }

    /// Link a newly pushed node at `new_index` into its enclosing parent's direct sibling chain in O(1).
    fn link_next_child(&mut self, new_index: NodeIndex) -> Result<SiblingPosition, ParseError> {
        let prev_link = if let Some(frame) = self.frames.last_mut() {
            let prev = frame.last_child;
            frame.last_child = SiblingLink::Node(new_index);
            prev
        } else {
            let prev = self.last_root;
            self.last_root = SiblingLink::Node(new_index);
            prev
        };
        match prev_link {
            SiblingLink::None => Ok(SiblingPosition::Only),
            SiblingLink::Node(prev_index) => {
                let prev_pos = constants::node_index_to_usize(prev_index)?;
                if let Some(prev_node) = self.nodes.get_mut(prev_pos) {
                    prev_node.sibling_position =
                        prev_node.sibling_position.append_following_sibling();
                }
                Ok(SiblingPosition::Last)
            }
        }
    }

    /// Open a branch node in preorder, incrementally linking it with any preceding sibling in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the node count reaches `NO_NODE`.
    #[inline]
    pub fn open_node(
        &mut self,
        kind: K,
        field: F,
        start: SourceOffset,
    ) -> Result<OpenNodeHandle, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        let next_index = index.checked_next()?;
        let position = self.link_next_child(index)?;
        if self.nodes.len() == self.nodes.capacity() {
            self.grow_nodes_gentle();
        }
        self.nodes.push(FlatNode::new(
            kind,
            field,
            SourceSpan::empty_at(start),
            next_index,
            position,
        ));
        self.frames.push(BuilderOpenFrame {
            index,
            last_child: SiblingLink::None,
        });
        Ok(OpenNodeHandle { index })
    }

    /// Pop and verify the innermost open frame matches `handle`, returning its slice slot and `subtree_end`.
    #[inline]
    fn pop_open_frame(&mut self, handle: OpenNodeHandle) -> Result<PoppedFrame, ParseError> {
        let Some(frame) = self.frames.pop() else {
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(NodeIndex::ROOT),
                actual: u32::from(handle.index),
            });
        };
        if frame.index != handle.index {
            self.frames.push(frame);
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(frame.index),
                actual: u32::from(handle.index),
            });
        }
        let subtree_end = NodeIndex::try_from(self.nodes.len())?;
        let pos = NodeCount::from(constants::node_index_to_usize(handle.index)?);
        Ok(PoppedFrame { pos, subtree_end })
    }

    /// Close the innermost open branch node, patching its exclusive `end` offset and `subtree_end` in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::UnbalancedBuilderFrame`] if `handle` is not the innermost open frame,
    /// or [`ParseError::NodeIndexOverflow`] if the finished node count reaches `NO_NODE`.
    #[inline]
    pub fn close_node(
        &mut self,
        handle: OpenNodeHandle,
        end: SourceOffset,
    ) -> Result<NodeIndex, ParseError> {
        let popped = self.pop_open_frame(handle)?;
        if let Some(node) = self.nodes.get_mut(usize::from(popped.pos)) {
            node.end = end;
            node.subtree_end = popped.subtree_end;
        }
        if self.frames.is_empty() && self.frames.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            self.frames.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        Ok(handle.index)
    }

    /// Close the innermost open branch node, patching both its [`SourceSpan`] and `subtree_end` in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::UnbalancedBuilderFrame`] if `handle` is not the innermost open frame,
    /// or [`ParseError::NodeIndexOverflow`] if the finished node count reaches `NO_NODE`.
    #[inline]
    pub fn close_node_with_span(
        &mut self,
        handle: OpenNodeHandle,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError> {
        let popped = self.pop_open_frame(handle)?;
        if let Some(node) = self.nodes.get_mut(usize::from(popped.pos)) {
            node.start = span.start;
            node.end = span.end;
            node.subtree_end = popped.subtree_end;
        }
        if self.frames.is_empty() && self.frames.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            self.frames.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        Ok(handle.index)
    }

    /// Push a complete leaf node in preorder, incrementally linking it with any preceding sibling in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the node count reaches `NO_NODE`.
    #[inline]
    pub fn push_leaf(
        &mut self,
        kind: K,
        field: F,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        let next_index = index.checked_next()?;
        let position = self.link_next_child(index)?;
        if self.nodes.len() == self.nodes.capacity() {
            self.grow_nodes_gentle();
        }
        self.nodes
            .push(FlatNode::new(kind, field, span, next_index, position));
        Ok(index)
    }

    /// Finalize the built flat tree, verifying non-emptiness and balanced frame closure.
    ///
    /// # Errors
    /// Returns [`ParseError::UnclosedBuilderFrames`] when open frames remain, or
    /// [`ParseError::EmptyTree`] when zero nodes were pushed.
    #[inline]
    pub fn finish(&self) -> Result<FlatTree<'_, K, F>, ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        if self.nodes.is_empty() {
            return Err(ParseError::EmptyTree);
        }
        Ok(FlatTree::from_slice(self.nodes.as_slice()))
    }

    /// Finalize the built flat tree, shrink transient open-frame scratch capacity down to
    /// [`DEFAULT_WALK_STACK_CAPACITY`], and validate every invariant against `source`.
    ///
    /// # Errors
    /// Returns [`ParseError::UnclosedBuilderFrames`] when open frames remain,
    /// [`ParseError::EmptyTree`] when zero nodes were pushed, or [`ParseError::InvalidTree`]
    /// if structural or UTF-8 span validation fails.
    #[inline]
    pub fn finish_and_validate(
        &mut self,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'_, K, F>, ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        if self.nodes.is_empty() {
            return Err(ParseError::EmptyTree);
        }
        self.frames.clear();
        if self.frames.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            self.frames.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        let validated = FlatTree::from_slice(self.nodes.as_slice()).validate(source)?;
        Ok(validated)
    }
}
