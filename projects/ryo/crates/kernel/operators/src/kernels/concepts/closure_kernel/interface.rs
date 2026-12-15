//! Execute the bound closure operation.
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Emit all reachable endpoints per graph partition.
pub(crate) trait ClosureKernelServicePort {
    /// Endpoints and graph keys supplied by the caller.
    type Arguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(
        &mut self,
        arguments: &Self::Arguments,
        scratch: &mut GraphScratch,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
