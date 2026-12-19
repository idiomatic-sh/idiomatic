//! Compile predicate and projection expressions against already-open columns.
use super::schema::{
    CompiledChecksRequest, FlatCheck, FlatChecks, FlatProj, FlatProjs, FlatVerdict,
    ProjectionSource, ScanFilter, SelectScanPlan,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, RowNumber};

/// Select a compiler once for all general and paired paths on this worker.
pub trait FlatEvalServicePort {
    /// Recorder shared by every compiler loan.
    type Kit: Instruments;
    /// The observer supplied by the caller.
    fn observer(&self) -> &Self::Kit;
    /// Compile against one set of columns without copying its readers.
    type Compiler<'a, C: ColumnRead + 'a>: FlatCompilerServicePort<'a, C>
        + From<(&'a Self, &'a [&'a [C]])>
        + 'a
    where
        Self: 'a;
}

/// Compiled operations borrow the same column readers through the scan.
pub trait FlatCompilerServicePort<'a, C> {
    /// Compile the checks that remain after candidate selection.
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> FlatChecks<'expr, C>
    where
        'a: 'expr;
    /// Bind precompiled check specs against opened column slices with zero AST parsing.
    fn bind_checks<'expr>(&self, request: CompiledChecksRequest<'_, 'expr>) -> FlatChecks<'expr, C>
    where
        'a: 'expr;
    /// Preserve fallback expressions when the cursor cannot be resolved, using precompiled specs when supplied.
    fn compile_projections<'expr>(&self, source: ProjectionSource<'expr>) -> FlatProjs<'expr, C>
    where
        'a: 'expr;
    /// Skip constraints already enforced by a bucket or a candidate index.
    fn plan_select_scan<'expr>(&self, filter: ScanFilter<'expr>) -> SelectScanPlan<'expr, C>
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
pub trait FlatRowsConstructorServicePort<'row, Program: ?Sized + 'row, E: 'row, Value>:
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
