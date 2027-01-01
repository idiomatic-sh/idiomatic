//! Draft AST arena mutation, flattening, and measured service contract.

use super::types::{ArenaDraftNode, FlattenStep, FlattenTarget, TreeArena};
use crate::tree::errors::ParseError;
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{BufferCapacity, SiblingLink, SourceSpan};

/// Measured draft-arena mutation, span-propagation, and preorder flattening service contract.
pub trait DraftServicePort: Send + Sync {
    /// Create an empty draft arena with zero initial heap allocations.
    fn empty_arena<K, F, M>(&self) -> TreeArena<K, F, M>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Ensure `arena`'s draft node vector has capacity for at least `min_capacity` elements.
    fn reserve<K, F, M>(&self, arena: &mut TreeArena<K, F, M>, min_capacity: BufferCapacity)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Clear and shrink `arena`'s draft node buffer and transient traversal stacks to bounded caps.
    fn release_scratch<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        max_node_cap: BufferCapacity,
        max_stack_cap: BufferCapacity,
    ) where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Allocate one detached [`ArenaDraftNode`] in `arena` and return its checked [`NodeIndex`].
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the arena reaches `NO_NODE` elements.
    fn alloc<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        kind: K,
        field: F,
        span: SourceSpan,
        meta: M,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Checked mutable lookup of the draft node at `index`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `index` is out of bounds.
    fn get_mut<'a, K, F, M>(
        &self,
        arena: &'a mut TreeArena<K, F, M>,
        index: NodeIndex,
    ) -> Result<&'a mut ArenaDraftNode<K, F, M>, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Mutable access to language-specific per-node draft metadata.
    fn meta_mut<'a, K, F, M>(&self, node: &'a mut ArenaDraftNode<K, F, M>) -> &'a mut M
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update the language-specific AST production kind in place.
    fn set_node_kind<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, kind: K)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update the incoming structural field role in place.
    fn set_node_field<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, field: F)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update the language-specific per-node metadata in place.
    fn set_node_meta<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, meta: M)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update the inclusive start byte offset in place.
    fn set_node_start<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, start: SourceOffset)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update the exclusive end byte offset in place.
    fn set_node_end<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, end: SourceOffset)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update both start and end byte offsets in place.
    fn set_node_span<K, F, M>(&self, node: &mut ArenaDraftNode<K, F, M>, span: SourceSpan)
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Update a mutable draft node's kind, field, and span under measurement.
    fn update_draft_node<K, F, M>(
        &self,
        node: &mut ArenaDraftNode<K, F, M>,
        kind: K,
        field: F,
        span: SourceSpan,
    ) where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Widen `index`'s span so it covers `span` (never shrinking either edge).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `index` is out of bounds.
    fn expand_span<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        index: NodeIndex,
        span: SourceSpan,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Extend `index`'s exclusive end byte offset to at least `end` (never shrinking).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `index` is out of bounds.
    fn expand_end<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Append `child` to the tail of `parent`'s direct children in O(1), keeping `child`'s field.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] on invalid indices, self-links, or duplicate attachment.
    fn append_child<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
        child: NodeIndex,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Append `child` to the tail of `parent`'s direct children in O(1) with `field`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] on invalid indices, self-links, or duplicate attachment.
    fn append_child_with_field<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
        child: NodeIndex,
        field: F,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Detach and return the first direct child of `parent` in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `parent` or its first child index is out of bounds.
    fn detach_first_child<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Detach and return the last direct child of `parent`.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] if `parent` or any child link is out of bounds.
    fn detach_last_child<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        parent: NodeIndex,
    ) -> Result<SiblingLink, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Propagate descendant spans bottom-up across `arena` rooted at `root`.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] or [`ParseError::InvalidTree`] on invalid indices.
    fn propagate_arena_spans<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        root: NodeIndex,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Initialize strictly iterative preorder flattening starting at `root`.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] if `root` is absent from the arena.
    fn begin_flatten<K, F, M>(
        &self,
        arena: &mut TreeArena<K, F, M>,
        root: NodeIndex,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Emit the next preorder node from `target.arena` into `target.builder`, or return [`FlattenStep::Done`].
    ///
    /// # Errors
    /// Returns [`ParseError`] if any draft index is out of bounds or `builder` rejects an operation.
    fn step_flatten<K, F, M>(
        &self,
        target: &mut FlattenTarget<'_, K, F, M>,
    ) -> Result<FlattenStep<K, F, M>, ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;

    /// Flatten `target.arena` rooted at `root` directly into `target.builder` in strictly iterative preorder.
    ///
    /// # Errors
    /// Propagates any [`ParseError`] from `arena` or `builder`.
    fn flatten_arena<K, F, M>(
        &self,
        root: NodeIndex,
        target: &mut FlattenTarget<'_, K, F, M>,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy,
        M: Copy;
}
