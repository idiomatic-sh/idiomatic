//! Recognize closure seed and destination equalities in a bound selection.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use ryo_table::ColumnNumber;

/// Identify a direct projection over a closure seed.
pub(crate) trait SeedBinding {
    /// Only the binder can construct a verified projection.
    type Projection<'a>: SeedColumns
    where
        Self: 'a;
    /// Borrow the direct projection when the seed can drive the traversal.
    fn seed_projection(&self, arguments: &SelectArguments) -> Option<Self::Projection<'_>>;
}

/// Borrow the validated columns without exposing construction of a projection.
pub(crate) trait SeedColumns {
    /// Source of each closure root.
    fn key(&self) -> ColumnNumber;
    /// Optional destination equality.
    fn residual(&self) -> Option<ColumnNumber>;
    /// Projection terms proved to be direct column references.
    fn terms(&self) -> &[Scalar];
}
