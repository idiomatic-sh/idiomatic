//! Compile predicate and projection expressions against already-open columns.
use super::schema::{ProjectionPrograms, ScalarProgram, ScanFilter, SelectScanPlan};

use crate::compare::types::{Scalar, SourceColumns};

use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;

/// Select a compiler once for all general and paired paths on this worker.
pub trait FlatEvalServicePort {
    /// Recorder shared by every compiler loan.
    type Kit: Instruments;
    /// The observer supplied by the caller.
    fn observer(&self) -> &Self::Kit;
    /// Compile against one set of columns without copying its readers.
    type Compiler<'a, C: ColumnRead + 'a>: FlatCompilerServicePort<'a, C>
        + From<(&'a Self, &'a [SourceColumns<C>])>
        + 'a
    where
        Self: 'a;
}

/// Compiled operations borrow the same column readers through the scan.
pub trait FlatCompilerServicePort<'a, C> {
    /// Compile the checks that remain after candidate selection.
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> ScalarProgram<'expr, C>
    where
        'a: 'expr;
    /// Compile each output in order, deferring missing inputs until the read is reached.
    fn compile_value<'expr>(&self, term: &'expr Scalar) -> ScalarProgram<'expr, C>
    where
        'a: 'expr;
    /// Compile the output list in authored order.
    fn compile_projections<'expr>(&self, source: &'expr [Scalar]) -> ProjectionPrograms<'expr, C>
    where
        'a: 'expr;
    /// Skip constraints already enforced by a bucket or a candidate index.
    fn plan_select_scan<'expr>(&self, filter: ScanFilter<'expr>) -> SelectScanPlan<'expr, C>
    where
        'a: 'expr;
}
