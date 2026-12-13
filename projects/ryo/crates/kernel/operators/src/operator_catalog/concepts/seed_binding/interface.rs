//! Recognize closure seed and destination equalities in a bound selection.
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::concepts::select_execution::types::SeedProjection;

/// Recognize closure seed and destination equalities in a bound selection.
pub(crate) trait SeedBinding {
    /// Borrow the direct projection when the seed can drive the traversal.
    fn seed_projection(&self, arguments: &SelectArguments) -> Option<SeedProjection<'_>>;
}
