//! Pure immutable read operations on [`ArenaDraftNode`] and [`TreeArena`].

use super::constants::NO_DRAFT_LINK;
use super::types::{ArenaDraftNode, AttachState, TreeArena};
use crate::tree::errors::{InvariantError, ParseError};
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{BufferCapacity, LeafClass, NodeCount, SiblingLink, SourceSpan};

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
    pub const fn attach_state(&self) -> AttachState {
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
}

impl<K, F, M> TreeArena<K, F, M>
where
    K: Copy,
    F: Copy,
    M: Copy,
{
    /// Number of draft nodes allocated in the arena so far.
    #[must_use = "returns the allocated draft node count"]
    #[inline]
    pub fn node_count(&self) -> NodeCount {
        NodeCount::from(self.nodes.len())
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

    /// Checked read-only lookup of the draft node at `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn get(&self, index: NodeIndex) -> Result<&ArenaDraftNode<K, F, M>, ParseError> {
        let len = self.nodes.len();
        let Ok(slot) = index.to_count() else {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len,
            }));
        };
        self.nodes
            .get(usize::from(slot))
            .ok_or(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(index),
                len,
            }))
    }

    /// Checked lookup of `index`'s recorded [`SourceSpan`].
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    #[inline]
    pub fn span(&self, index: NodeIndex) -> Result<SourceSpan, ParseError> {
        Ok(self.get(index)?.span())
    }
}
