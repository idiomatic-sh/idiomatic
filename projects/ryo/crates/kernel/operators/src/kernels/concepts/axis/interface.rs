//! Materialized or native hierarchy traversal.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::prepare::types::{BoundNode, PreparedProgram};

/// An invocation with its actual readers and output writer selected.
pub(crate) trait AxisServicePort<'scan> {
    /// Recorder supplied by the worker.
    type Kit: instrumentation::Instruments + 'scan;
    /// Borrow the worker recorder throughout the walk.
    fn observer(&self) -> &'scan Self::Kit;
    /// Evaluate only when the source and any materialized domain are nonempty.
    fn walk(
        self,
        program: &PreparedProgram,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault>;
    /// Traverse the materialized hierarchy, checking all three source shapes.
    fn run_filled(
        self,
        args: &AxisArguments,
        shapes: &[ryo_table::table::schema::Shape],
    ) -> Result<(), OperatorFault>;
}
