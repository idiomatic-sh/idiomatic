//! Compile predicate and projection expressions against already-open columns.
use super::schema::{FlatCheck, FlatProj, SelectScanPlan};
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Selection;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;

/// Compiled operations borrow the same column readers through the scan.
pub(crate) trait FlatEvalServicePort<'a, C> {
    /// Compile the checks that remain after candidate selection.
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> Vec<FlatCheck<'expr, C>>
    where
        'a: 'expr;
    /// Preserve fallback expressions when the cursor cannot be resolved.
    fn compile_projections<'expr>(&self, values: &'expr [Scalar]) -> Vec<FlatProj<'expr, C>>
    where
        'a: 'expr;
    /// Skip constraints already enforced by a bucket or a candidate index.
    fn plan_select_scan<'expr>(
        &self,
        select: &'expr Selection,
        input_count: Count,
        bucketed_first: Option<ColumnNumber>,
    ) -> SelectScanPlan<'expr, C>
    where
        'a: 'expr;
}
