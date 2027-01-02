//! Local service contract for the profiled flat-tree invariant validator.

use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as ParserFlatTreeValidatorServicePort;
use ryo_parser::tree::errors::InvariantError;
use ryo_parser::tree::types::{FlatTree, ParserSource};

/// Profiled flat-tree invariant validator implementing the parser interface validator port.
pub trait FlatTreeValidatorServicePort: ParserFlatTreeValidatorServicePort {
    /// Validate every structural, UTF-8 boundary, containment, monotonicity, and sibling-link
    /// invariant of `tree` against `source`.
    ///
    /// # Errors
    /// Returns the first [`InvariantError`] violated by `tree`.
    fn check_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy;
}
