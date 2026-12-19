//! Materialized or native hierarchy traversal.
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::prepare::types::BoundNode;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;

/// An invocation with its actual readers and output writer selected.
pub trait AxisServicePort<'scan> {
    /// Recorder supplied by the worker.
    type Kit: Instruments + 'scan;
    /// Borrow the worker recorder throughout the walk.
    fn observer(&self) -> &'scan Self::Kit;
    /// Evaluate only when the source and any materialized domain are nonempty.
    ///
    /// # Errors
    /// Returns input and hierarchy errors without publishing a partial walk.
    fn walk(
        self,
        plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault>;
    /// Traverse the materialized hierarchy, checking all three source shapes.
    ///
    /// # Errors
    /// Returns a binding error for incompatible input columns or traversal direction.
    fn run_filled(self, args: &AxisArguments, shapes: &[Shape]) -> Result<(), OperatorFault>;
}
