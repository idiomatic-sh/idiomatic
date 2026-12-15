//! Propagate state transitions from roots over the supplied lattice.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Propagate state transitions from roots over the supplied lattice.
pub(crate) trait WorklistKernelServicePort {
    /// Reusable storage owned by this worker.
    type Scratch;
    /// Authored traversal arguments.
    type Arguments;
    /// Propagate state transitions from roots over the supplied lattice.
    fn write_worklist(
        &mut self,
        arguments: &Self::Arguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
        scratch: &mut Self::Scratch,
    ) -> Result<(), OperatorFault>;
}
