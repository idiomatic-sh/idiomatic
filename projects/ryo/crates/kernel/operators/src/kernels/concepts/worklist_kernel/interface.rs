//! Propagate state transitions from roots over the supplied lattice.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use ryo_table::table::schema::Shape;

/// Propagate state transitions from roots over the supplied lattice.
pub(crate) trait WorklistKernelServicePort {
    /// Propagate state transitions from roots over the supplied lattice.
    fn write_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
