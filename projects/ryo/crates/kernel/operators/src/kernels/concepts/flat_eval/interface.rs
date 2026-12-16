//! Compile predicate and projection expressions against already-open columns.
use super::schema::{FlatCheck, FlatProj, FlatVerdict, SelectScanPlan};
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::{CellWord, RowNumber};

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
    /// Select a conjunction loan over the compiled readers and the active evaluator.
    fn predicate<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, [FlatCheck<'row, C>], E, FlatVerdict>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row;
    /// Select a single output expression under the same scalar policy.
    fn projection<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, FlatProj<'row, C>, E, CellWord>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row;
}

/// Bind a compiled program and its evaluator before observing row ordinals.
pub(crate) trait FlatRowsConstructorServicePort<'row, Program: ?Sized + 'row, E: 'row, Value>:
    FnOnce(&'row Program, &'row mut E) -> Self::Worker
{
    /// One bound evaluator may be used for any number of rows.
    type Worker: FlatRowsServicePort<Output = Value> + 'row;
}

impl<'row, Program: ?Sized + 'row, E: 'row, Value, Bind, Worker>
    FlatRowsConstructorServicePort<'row, Program, E, Value> for Bind
where
    Bind: FnOnce(&'row Program, &'row mut E) -> Worker,
    Worker: FlatRowsServicePort<Output = Value> + 'row,
{
    type Worker = Worker;
}
