//! Pure flat-tree and auxiliary-span invariant validation port.

use crate::tree::errors::InvariantError;
use crate::tree::types::{FlatTree, ParserSource, SourceSpan};

/// Port validating structural, UTF-8 boundary, containment, monotonicity, and sibling-link
/// invariants on a finished [`FlatTree`] and monotonic auxiliary source spans.
pub trait FlatTreeValidatorServicePort: Clone + Send + Sync + 'static {
    /// Validate every structural, UTF-8 boundary, containment, monotonicity, and sibling-link
    /// invariant of `tree` against `source` in strictly iterative O(N) time and O(1) call stack.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] violated by `tree`.
    fn validate_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy;

    /// Validate that every span yielded by `spans` is monotonic by start offset, non-inverted,
    /// within `source` bounds, and aligned on UTF-8 character boundaries.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] violated by `spans`.
    fn validate_monotonic_spans(
        &self,
        source: ParserSource<'_>,
        spans: impl IntoIterator<Item = SourceSpan>,
    ) -> Result<(), InvariantError>;
}
