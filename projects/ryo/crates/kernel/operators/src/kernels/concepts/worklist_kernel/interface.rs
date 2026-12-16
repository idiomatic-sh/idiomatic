//! Propagate state transitions from roots over the supplied lattice.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;

/// Propagate state transitions from roots over the supplied lattice.
pub(crate) trait WorklistKernelServicePort<'scan> {
    /// The recorder selected for the active worker.
    type Kit: Instruments + 'scan;
    /// Measure the complete item before resolving the input schemas.
    fn recorder(&self) -> &'scan Self::Kit;

    /// Propagate state transitions from roots over the supplied lattice.
    fn write_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
