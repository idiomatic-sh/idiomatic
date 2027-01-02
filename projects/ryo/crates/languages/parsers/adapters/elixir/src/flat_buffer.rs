//! Passive reusable flat-preorder Elixir AST buffer with O(1) incremental sibling linking.

use crate::syntax::{Field, NodeKind};
use ryo_parser::tree::errors::{InvariantError, ParseError, SiblingPosition};
use ryo_parser::tree::schema::{
    GENTLE_GROWTH_DIVISOR, GENTLE_GROWTH_THRESHOLD, NODE_INDEX_ROOT, NodeIndex, SourceOffset,
};
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatNode, FlatNodeParts, FlatTree, SiblingLink,
    SourceSpan,
};

/// Advance the previous sibling's [`SiblingPosition`] when appending a following sibling.
#[inline]
const fn append_following_sibling(prev: SiblingPosition) -> SiblingPosition {
    match prev {
        SiblingPosition::Only | SiblingPosition::First => SiblingPosition::First,
        SiblingPosition::Last | SiblingPosition::Middle => SiblingPosition::Middle,
    }
}

/// Passive handle referencing an open branch node inside [`ElixirFlatBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirOpenHandle {
    /// Preorder index of the open branch node.
    index: NodeIndex,
}

impl ElixirOpenHandle {
    /// Preorder index of the opened branch node.
    #[inline]
    pub(crate) const fn index(self) -> NodeIndex {
        self.index
    }
}

/// Active open parent frame tracked inside [`ElixirFlatBuffer`].
#[derive(Clone, Copy, Debug)]
struct ElixirOpenFrame {
    /// Preorder index of the open branch node.
    index: NodeIndex,
    /// Most recently pushed direct child under this open branch.
    last_child: SiblingLink,
}

/// Passive reusable flat-preorder AST buffer owned by [`crate::Storage`].
#[derive(Debug)]
pub(crate) struct ElixirFlatBuffer {
    /// Contiguous 16-byte flat preorder Elixir AST nodes.
    nodes: Vec<FlatNode<NodeKind, Field>>,
    /// Explicit stack of open branch frames awaiting `close_node`.
    frames: Vec<ElixirOpenFrame>,
    /// Most recent top-level node pushed outside any open frame.
    last_root: SiblingLink,
}

impl ElixirFlatBuffer {
    /// Allocate a flat buffer pre-reserved with `capacity`.
    #[inline]
    pub(crate) fn with_capacity(capacity: BuilderCapacity) -> Self {
        Self {
            nodes: Vec::with_capacity(usize::from(capacity.nodes)),
            frames: Vec::with_capacity(usize::from(capacity.frames)),
            last_root: SiblingLink::None,
        }
    }

    /// Total retained element capacity across flat nodes and open branch frames.
    #[inline]
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.nodes.capacity().saturating_add(self.frames.capacity()))
    }

    /// Retained open-frame stack capacity in elements.
    #[cfg(test)]
    #[inline]
    pub(crate) fn retained_frame_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.frames.capacity())
    }

    /// Clear all nodes and frames, shrinking retained capacities back to `capacity`.
    #[inline]
    pub(crate) fn reset(&mut self, capacity: BuilderCapacity) {
        let node_cap = usize::from(capacity.nodes);
        self.nodes.clear();
        if self.nodes.capacity() > node_cap {
            self.nodes.shrink_to(node_cap);
        }
        let frame_cap = usize::from(capacity.frames);
        self.frames.clear();
        if self.frames.capacity() > frame_cap {
            self.frames.shrink_to(frame_cap);
        }
        self.last_root = SiblingLink::None;
    }

    /// Grow the internal node buffer gently (+25%) above [`GENTLE_GROWTH_THRESHOLD`].
    #[cold]
    #[inline(never)]
    fn grow_nodes_gentle(&mut self) {
        let cap = self.nodes.capacity();
        if cap >= GENTLE_GROWTH_THRESHOLD {
            let extra = (cap / GENTLE_GROWTH_DIVISOR).max(GENTLE_GROWTH_THRESHOLD);
            self.nodes.reserve_exact(extra);
        }
    }

    /// Link a newly pushed node at `new_index` into its enclosing parent's direct sibling chain in O(1).
    #[inline]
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
                let prev_pos = usize::try_from(u32::from(prev_index))
                    .map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
                if let Some(prev_slot) = self.nodes.get_mut(prev_pos) {
                    prev_slot.sibling_position =
                        append_following_sibling(prev_slot.sibling_position);
                }
                Ok(SiblingPosition::Last)
            }
        }
    }

    /// Open a branch node in preorder, linking it with any preceding sibling in O(1).
    #[inline]
    pub(crate) fn open_node(
        &mut self,
        kind: NodeKind,
        field: Field,
        start: SourceOffset,
    ) -> Result<ElixirOpenHandle, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        let next = NodeIndex::try_from(u32::from(index).saturating_add(1_u32))?;
        let sibling_position = self.link_next_child(index)?;
        if self.nodes.len() == self.nodes.capacity()
            && self.nodes.capacity() >= GENTLE_GROWTH_THRESHOLD
        {
            self.grow_nodes_gentle();
        }
        self.nodes.push(FlatNode::from(FlatNodeParts {
            kind,
            field,
            span: SourceSpan { start, end: start },
            subtree_end: next,
            sibling_position,
        }));
        self.frames.push(ElixirOpenFrame {
            index,
            last_child: SiblingLink::None,
        });
        Ok(ElixirOpenHandle { index })
    }

    /// Push a complete leaf node in preorder, linking it with any preceding sibling in O(1).
    #[inline]
    pub(crate) fn push_leaf(
        &mut self,
        kind: NodeKind,
        field: Field,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError> {
        let index = NodeIndex::try_from(self.nodes.len())?;
        let next = NodeIndex::try_from(u32::from(index).saturating_add(1_u32))?;
        let sibling_position = self.link_next_child(index)?;
        if self.nodes.len() == self.nodes.capacity()
            && self.nodes.capacity() >= GENTLE_GROWTH_THRESHOLD
        {
            self.grow_nodes_gentle();
        }
        self.nodes.push(FlatNode::from(FlatNodeParts {
            kind,
            field,
            span,
            subtree_end: next,
            sibling_position,
        }));
        Ok(index)
    }

    /// Close the innermost open branch node, updating its end offset and `subtree_end`.
    #[inline]
    pub(crate) fn close_node(
        &mut self,
        handle: ElixirOpenHandle,
        end: SourceOffset,
    ) -> Result<NodeIndex, ParseError> {
        let Some(top) = self.frames.pop() else {
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(NODE_INDEX_ROOT),
                actual: u32::from(handle.index),
            });
        };
        if top.index != handle.index {
            self.frames.push(top);
            return Err(ParseError::UnbalancedBuilderFrame {
                expected: u32::from(top.index),
                actual: u32::from(handle.index),
            });
        }
        let subtree_end = NodeIndex::try_from(self.nodes.len())?;
        let pos = usize::try_from(u32::from(handle.index))
            .map_err(|_| ParseError::NodeIndexOverflow { index: usize::MAX })?;
        let len = self.nodes.len();
        let slot = self.nodes.get_mut(pos).ok_or(ParseError::InvalidTree(
            InvariantError::NodeOutOfBounds {
                index: u32::from(handle.index),
                len,
            },
        ))?;
        slot.end = end;
        slot.subtree_end = subtree_end;
        Ok(handle.index)
    }

    /// Validate O(1) root and frame closure invariants before lending the tree.
    #[inline]
    pub(crate) fn validate_finished(&self) -> Result<(), ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        let Some(&root) = self.nodes.first() else {
            return Err(ParseError::EmptyTree);
        };
        let total = NodeIndex::try_from(self.nodes.len())?;
        if root.subtree_end != total {
            return Err(ParseError::InvalidTree(
                InvariantError::RootSubtreeMismatch {
                    expected_end: u32::from(total),
                    actual_end: u32::from(root.subtree_end),
                },
            ));
        }
        if root.sibling_position != SiblingPosition::Only {
            return Err(ParseError::InvalidTree(InvariantError::RootHasSiblings {
                position: root.sibling_position,
            }));
        }
        Ok(())
    }

    /// Borrow the finished [`FlatTree`] when all open frames are closed and non-empty.
    #[inline]
    pub(crate) fn finish(&self) -> Result<FlatTree<'_, NodeKind, Field>, ParseError> {
        if !self.frames.is_empty() {
            return Err(ParseError::UnclosedBuilderFrames {
                remaining: self.frames.len(),
            });
        }
        if self.nodes.is_empty() {
            return Err(ParseError::EmptyTree);
        }
        Ok(FlatTree::from(self.nodes.as_slice()))
    }
}
