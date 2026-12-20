//! Plan the projection and the candidate path against the graph's bound expressions.
use super::types::{BoundProjectionValues, DeferredAdmission, SelectionTarget};
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Selection;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Internal compiler keeps bound expressions private.
pub(crate) trait SelectionCompilerServicePort {
    /// Preserve the original condition, expressions and deferred fault.
    fn build_selection(
        &self,
        target: SelectionTarget<'_>,
        shapes: &[&Shape],
        condition: Scalar,
        values: BoundProjectionValues,
        admission: DeferredAdmission,
        symbols: &Dictionary,
    ) -> Selection;
}
