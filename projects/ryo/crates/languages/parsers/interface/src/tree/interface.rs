//! Flat preorder tree construction and measured structural validation contracts.

use super::errors::{InvariantError, ParseError};
use super::schema::{NodeIndex, SourceOffset};
use super::types::{
    BufferCapacity, BuilderCapacity, FlatTree, FlatTreeBuilder, OpenNodeHandle, ParserSource,
    SourceSpan, ValidatedFlatTree,
};

/// Measured flat-preorder tree construction, validation, and finalization service contract.
pub trait TreeServicePort: Send + Sync {
    /// Construct an empty flat tree builder with zero initial heap allocations.
    fn empty_builder<K, F>(&self) -> FlatTreeBuilder<K, F>
    where
        K: Copy,
        F: Copy;

    /// Construct an empty flat tree builder pre-reserved with `capacity`.
    fn builder_with_capacity<K, F>(&self, capacity: BuilderCapacity) -> FlatTreeBuilder<K, F>
    where
        K: Copy,
        F: Copy;

    /// Clear all nodes and open frames in `builder`, shrinking retained capacities to `capacity`.
    fn reset_builder<K, F>(&self, builder: &mut FlatTreeBuilder<K, F>, capacity: BuilderCapacity)
    where
        K: Copy,
        F: Copy;

    /// Ensure `builder`'s node buffer has capacity for at least `min_capacity` nodes.
    fn reserve_nodes<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        min_capacity: BufferCapacity,
    ) where
        K: Copy,
        F: Copy;

    /// Ensure exact capacity for at least `min_capacity` nodes without 2x over-allocation.
    fn reserve_nodes_exact<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        min_capacity: BufferCapacity,
    ) where
        K: Copy,
        F: Copy;

    /// Update the production `kind` of an open branch node in O(1) without affecting tree links.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `handle` is invalid.
    fn set_open_kind<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        kind: K,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy;

    /// Update the [`SourceSpan`] (`start` and `end`) of an open branch node in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `handle` is invalid.
    fn update_open_span<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        span: SourceSpan,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy;

    /// Extend the exclusive `end` byte offset of an already-pushed node in O(1) (never shrinking).
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidTree`] with [`InvariantError::NodeOutOfBounds`] if `index` is out of bounds.
    fn extend_node_end<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        index: NodeIndex,
        end: SourceOffset,
    ) -> Result<(), ParseError>
    where
        K: Copy,
        F: Copy;

    /// Open a branch node in preorder, incrementally linking it with any preceding sibling in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the node count reaches `NO_NODE`.
    fn open_node<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        kind: K,
        field: F,
        start: SourceOffset,
    ) -> Result<OpenNodeHandle, ParseError>
    where
        K: Copy,
        F: Copy;

    /// Close the innermost open branch node, patching its exclusive `end` offset and `subtree_end` in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::UnbalancedBuilderFrame`] if `handle` is not the innermost open frame,
    /// or [`ParseError::NodeIndexOverflow`] if the finished node count reaches `NO_NODE`.
    fn close_node<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        end: SourceOffset,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy;

    /// Close the innermost open branch node, patching both its [`SourceSpan`] and `subtree_end` in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::UnbalancedBuilderFrame`] if `handle` is not the innermost open frame,
    /// or [`ParseError::NodeIndexOverflow`] if the finished node count reaches `NO_NODE`.
    fn close_node_with_span<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        handle: OpenNodeHandle,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy;

    /// Push a complete leaf node in preorder, incrementally linking it with any preceding sibling in O(1).
    ///
    /// # Errors
    /// Returns [`ParseError::NodeIndexOverflow`] if the node count reaches `NO_NODE`.
    fn push_leaf<K, F>(
        &self,
        builder: &mut FlatTreeBuilder<K, F>,
        kind: K,
        field: F,
        span: SourceSpan,
    ) -> Result<NodeIndex, ParseError>
    where
        K: Copy,
        F: Copy;

    /// Validate every structural, UTF-8 boundary, containment, monotonicity, and sibling-link
    /// invariant of `tree` against `source`.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] encountered during linear preorder verification.
    fn validate_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy;

    /// Validate that every span in `spans` is monotonic by start offset, non-inverted, within
    /// `source` bounds, and aligned on UTF-8 character boundaries.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] discovered while scanning `spans`.
    fn validate_monotonic_spans(
        &self,
        spans: impl IntoIterator<Item = SourceSpan>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>;

    /// Validate `tree` against `source` and wrap it in a [`ValidatedFlatTree`] proof.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] violated by `tree`.
    fn validate_tree<'a, K, F>(
        &self,
        tree: FlatTree<'a, K, F>,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'a, K, F>, InvariantError>
    where
        K: Copy,
        F: Copy;

    /// Finalize and validate `builder` against `source` under measurement.
    ///
    /// # Errors
    /// Propagates any [`ParseError`] from finalizing or validating `builder`.
    fn finish_builder<'a, K, F>(
        &self,
        builder: &'a mut FlatTreeBuilder<K, F>,
        source: ParserSource<'_>,
    ) -> Result<ValidatedFlatTree<'a, K, F>, ParseError>
    where
        K: Copy,
        F: Copy;
}
