//! Measured flat-tree construction and validation service plus value conversions.

use super::constants::{
    FINISH_BUILDER_POINT, VALIDATE_FLAT_TREE_POINT, VALIDATE_MONOTONIC_SPANS_POINT,
    VALIDATE_TREE_POINT,
};
use super::errors::{InvariantError, ParseError, SiblingPosition};
use super::interface::TreeServicePort;
use super::schema::{
    DEFAULT_WALK_STACK_CAPACITY, GENTLE_GROWTH_DIVISOR, GENTLE_GROWTH_THRESHOLD, NO_NODE,
    NodeIndex, SourceOffset,
};
use super::types::{
    BufferCapacity, BuilderCapacity, BuilderOpenFrame, FlatNode, FlatNodeParts, FlatTree,
    FlatTreeBuilder, NodeCount, OpenNodeHandle, ParserSource, SiblingLink, SourceSpan,
    ValidatedFlatTree,
};
use instrumentation::{Instruments, PointName};

/// Transition an existing child's sibling boundary when a following sibling is appended.
#[inline]
const fn append_following_sibling(position: SiblingPosition) -> SiblingPosition {
    match position {
        SiblingPosition::Only | SiblingPosition::First => SiblingPosition::First,
        SiblingPosition::Middle | SiblingPosition::Last => SiblingPosition::Middle,
    }
}

/// Construct an out-of-bounds [`ParseError`] for `index` against `len`.
#[inline]
fn out_of_bounds(index: NodeIndex, len: NodeCount) -> ParseError {
    ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
        index: u32::from(index),
        len: usize::from(len),
    })
}

impl From<NodeIndex> for SiblingLink {
    #[inline]
    fn from(index: NodeIndex) -> Self {
        Self::Node(index)
    }
}

impl From<SiblingLink> for u32 {
    #[inline]
    fn from(link: SiblingLink) -> Self {
        match link {
            SiblingLink::None => NO_NODE,
            SiblingLink::Node(index) => index.0,
        }
    }
}

impl From<u32> for SiblingLink {
    #[inline]
    fn from(raw: u32) -> Self {
        if raw == NO_NODE {
            Self::None
        } else {
            Self::Node(NodeIndex(raw))
        }
    }
}

impl SourceSpan {
    /// Construct a half-open source span `[start, end)`.
    #[must_use = "returns the constructed half-open source span"]
    #[inline]
    pub const fn range(start: SourceOffset, end: SourceOffset) -> Self {
        Self { start, end }
    }

    /// Construct a zero-width source span positioned at `offset`.
    #[must_use = "returns the zero-width source span"]
    #[inline]
    pub const fn empty_at(offset: SourceOffset) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }
}

impl<K, F> From<FlatNodeParts<K, F>> for FlatNode<K, F>
where
    K: Copy,
    F: Copy,
{
    #[inline]
    fn from(parts: FlatNodeParts<K, F>) -> Self {
        Self {
            start: parts.span.start,
            end: parts.span.end,
            subtree_end: parts.subtree_end,
            kind: parts.kind,
            field: parts.field,
            sibling_position: parts.sibling_position,
        }
    }
}

impl<'a, K, F> From<&'a [FlatNode<K, F>]> for FlatTree<'a, K, F>
where
    K: Copy,
    F: Copy,
{
    #[inline]
    fn from(nodes: &'a [FlatNode<K, F>]) -> Self {
        Self { nodes }
    }
}

impl<K, F> From<BuilderCapacity> for FlatTreeBuilder<K, F>
where
    K: Copy,
    F: Copy,
{
    #[inline]
    fn from(capacity: BuilderCapacity) -> Self {
        Self {
            nodes: Vec::with_capacity(usize::from(capacity.nodes)),
            frames: Vec::with_capacity(usize::from(capacity.frames)),
            last_root: SiblingLink::None,
        }
    }
}

/// Popped builder frame location and finalized exclusive subtree end index.
#[derive(Clone, Copy, Debug)]
struct PoppedFrame {
    /// Slice slot of the closed branch node.
    pos: NodeCount,
    /// Exclusive preorder index marking the end of the closed node's subtree.
    subtree_end: NodeIndex,
}

/// Measured flat-preorder tree construction and validation service.
#[derive(Clone, Debug)]
pub(super) struct TreeService<I>
where
    I: Instruments,
{
    /// Instrumentation recorder bound at construction.
    instruments: I,
}

impl<I> TreeService<I>
where
    I: Instruments,
{
    /// Construct the tree service bound to `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Grow the internal node buffer gently (+25%) above [`GENTLE_GROWTH_THRESHOLD`].
    #[cold]
    #[inline(never)]
    fn grow_nodes_gentle<K, F>(nodes: &mut Vec<FlatNode<K, F>>) {
        let cap = nodes.capacity();
        if cap >= GENTLE_GROWTH_THRESHOLD {
            let extra = (cap / GENTLE_GROWTH_DIVISOR).max(GENTLE_GROWTH_THRESHOLD);
            nodes.reserve_exact(extra);
        }
    }

    /// Link a newly pushed node at `new_index` into its enclosing parent's direct sibling chain in O(1).
    fn link_next_child<K, F>(
        builder: &mut FlatTreeBuilder<K, F>,
        new_index: NodeIndex,
    ) -> Result<SiblingPosition, ParseError> {
        let prev_link = if let Some(frame) = builder.frames.last_mut() {
            let prev = frame.last_child;
            frame.last_child = SiblingLink::Node(new_index);
            prev
        } else {
            let prev = builder.last_root;
            builder.last_root = SiblingLink::Node(new_index);
            prev
        };
        match prev_link {
            SiblingLink::None => Ok(SiblingPosition::Only),
            SiblingLink::Node(prev_index) => {
                let prev_pos = usize::from(prev_index.to_count()?);
                if let Some(prev_node) = builder.nodes.get_mut(prev_pos) {
                    prev_node.sibling_position =
                        append_following_sibling(prev_node.sibling_position);
                }
                Ok(SiblingPosition::Last)
            }
        }
    }

    /// Pop and verify the innermost open frame matches `handle`, returning its slice slot and `subtree_end`.
    #[inline]
    fn pop_open_frame<K, F>(
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
    ) -> Result<PoppedFrame, ParseError> {
        let Some(frame) = builder.frames.pop() else {
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(NodeIndex::ROOT),
                actual: u32::from(handle.index),
            });
        };
        if frame.index != handle.index {
            builder.frames.push(frame);
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(frame.index),
                actual: u32::from(handle.index),
            });
        }
        let subtree_end = NodeIndex::try_from(builder.nodes.len())?;
        let pos = handle.index.to_count()?;
        Ok(PoppedFrame { pos, subtree_end })
    }
}

impl<I> TreeServicePort for TreeService<I>
where
    I: Instruments,
{
    #[inline]
    fn empty_builder<K, F>(&self) -> FlatTreeBuilder<K, F>
    where
        K: Copy,
        F: Copy,
    {
        FlatTreeBuilder {
            nodes: Vec::new(),
            frames: Vec::new(),
            last_root: SiblingLink::None,
        }
    }

    #[inline]
    fn builder_with_capacity<K, F>(&self, capacity: BuilderCapacity) -> FlatTreeBuilder<K, F>
    where
        K: Copy,
        F: Copy,
    {
        FlatTreeBuilder::from(capacity)
    }

    #[inline]
    fn reset_builder<K, F>(&self, builder: &mut FlatTreeBuilder<K, F>, capacity: BuilderCapacity)
    where
        K: Copy,
        F: Copy,
    {
        let node_limit = usize::from(capacity.nodes);
        builder.nodes.clear();
        if builder.nodes.capacity() > node_limit {
            builder.nodes.shrink_to(node_limit);
        }
        let frame_limit = usize::from(capacity.frames);
        builder.frames.clear();
        if builder.frames.capacity() > frame_limit {
            builder.frames.shrink_to(frame_limit);
        }
        builder.last_root = SiblingLink::None;
    }

    #[inline]
    fn reserve_nodes<K, F>(&self, builder: &mut FlatTreeBuilder<K, F>, min_capacity: BufferCapacity)
    where
        K: Copy,
        F: Copy,
    {
        let target = usize::from(min_capacity);
        if builder.nodes.capacity() < target {
            builder
                .nodes
                .reserve(target.saturating_sub(builder.nodes.len()));
        }
    }

    #[inline]
    fn reserve_nodes_exact<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        min_capacity: BufferCapacity,
    ) where
        K: Copy,
        F: Copy,
    {
        let target = usize::from(min_capacity);
        if builder.nodes.capacity() < target {
            builder
                .nodes
                .reserve_exact(target.saturating_sub(builder.nodes.len()));
        }
    }

    #[inline]
    fn set_open_kind<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        kind: K,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let len = NodeCount::from(builder.nodes.len());
        let pos = usize::from(handle.index.to_count()?);
        let Some(node) = builder.nodes.get_mut(pos) else {
            return Err(out_of_bounds(handle.index, len));
        };
        node.kind = kind;
        Ok(())
    }

    #[inline]
    fn update_open_span<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        span: SourceSpan,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let len = NodeCount::from(builder.nodes.len());
        let pos = usize::from(handle.index.to_count()?);
        let Some(node) = builder.nodes.get_mut(pos) else {
            return Err(out_of_bounds(handle.index, len));
        };
        node.start = span.start;
        node.end = span.end;
        Ok(())
    }

    #[inline]
    fn extend_node_end<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let len = NodeCount::from(builder.nodes.len());
        let pos = usize::from(index.to_count()?);
        let Some(node) = builder.nodes.get_mut(pos) else {
            return Err(out_of_bounds(index, len));
        };
        if end > node.end {
            node.end = end;
        }
        Ok(())
    }

    #[inline]
    fn open_node<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        kind: K,
        field: F,
        start: SourceOffset,
    ) -> Result<OpenNodeHandle, ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let index = NodeIndex::try_from(builder.nodes.len())?;
        let next_index = index.checked_next()?;
        let position = Self::link_next_child(builder, index)?;
        if builder.nodes.len() == builder.nodes.capacity() {
            Self::grow_nodes_gentle(&mut builder.nodes);
        }
        builder.nodes.push(FlatNode::from(FlatNodeParts {
            kind,
            field,
            span: SourceSpan::empty_at(start),
            subtree_end: next_index,
            sibling_position: position,
        }));
        builder.frames.push(BuilderOpenFrame {
            index,
            last_child: SiblingLink::None,
        });
        Ok(OpenNodeHandle { index })
    }

    #[inline]
    fn close_node<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        end: SourceOffset,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let popped = Self::pop_open_frame(builder, handle)?;
        if let Some(node) = builder.nodes.get_mut(usize::from(popped.pos)) {
            node.end = end;
            node.subtree_end = popped.subtree_end;
        }
        if builder.frames.is_empty() && builder.frames.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            builder.frames.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        Ok(handle.index)
    }

    #[inline]
    fn close_node_with_span<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let popped = Self::pop_open_frame(builder, handle)?;
        if let Some(node) = builder.nodes.get_mut(usize::from(popped.pos)) {
            node.start = span.start;
            node.end = span.end;
            node.subtree_end = popped.subtree_end;
        }
        if builder.frames.is_empty() && builder.frames.capacity() > DEFAULT_WALK_STACK_CAPACITY {
            builder.frames.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
        }
        Ok(handle.index)
    }

    #[inline]
    fn push_leaf<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        kind: K,
        field: F,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy,
    {
        let index = NodeIndex::try_from(builder.nodes.len())?;
        let next_index = index.checked_next()?;
        let position = Self::link_next_child(builder, index)?;
        if builder.nodes.len() == builder.nodes.capacity() {
            Self::grow_nodes_gentle(&mut builder.nodes);
        }
        builder.nodes.push(FlatNode::from(FlatNodeParts {
            kind,
            field,
            span,
            subtree_end: next_index,
            sibling_position: position,
        }));
        Ok(index)
    }

    fn validate_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        self.instruments
            .measure(PointName::from(VALIDATE_FLAT_TREE_POINT), || {
                tree.validate(source).map(|_| ())
            })
    }

    fn validate_monotonic_spans(
        &self,
        spans: impl IntoIterator<Item = SourceSpan>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError> {
        self.instruments
            .measure(PointName::from(VALIDATE_MONOTONIC_SPANS_POINT), || {
                source.validate_monotonic_spans(spans)
            })
    }

    fn validate_tree<'a, K, F>(
        &self,
        tree: FlatTree<'a, K, F>,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'a, K, F>, InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        self.instruments
            .measure(PointName::from(VALIDATE_TREE_POINT), || {
                tree.validate(source)
            })
    }

    fn finish_builder<'a, K, F>(
        &self,
        builder: &'a mut FlatTreeBuilder<K, F>,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'a, K, F>, ParseError>
    where
        K: Copy,
        F: Copy,
    {
        self.instruments
            .measure(PointName::from(FINISH_BUILDER_POINT), || {
                if !builder.frames.is_empty() {
                    return Err(ParseError::UnclosedBuilderFrames {
                        remaining: builder.frames.len(),
                    });
                }
                if builder.nodes.is_empty() {
                    return Err(ParseError::EmptyTree);
                }
                builder.frames.clear();
                if builder.frames.capacity() > DEFAULT_WALK_STACK_CAPACITY {
                    builder.frames.shrink_to(DEFAULT_WALK_STACK_CAPACITY);
                }
                let validated = FlatTree::from(builder.nodes.as_slice()).validate(source)?;
                Ok(validated)
            })
    }
}
