//! Execute the bound cycles operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Emit the members of cyclic components.
pub(crate) trait CyclesKernelServicePort {
    /// Endpoints and graph keys supplied by the caller.
    type Arguments;
    /// Emit the members of cyclic components.
    fn cycles(
        &mut self,
        arguments: &Self::Arguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
