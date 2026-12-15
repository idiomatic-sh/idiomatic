//! Execute the bound follow operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Emit reachable fixed points per graph partition.
pub(crate) trait FollowKernelServicePort {
    /// Endpoints and graph keys supplied by the caller.
    type Arguments;
    /// Emit reachable fixed points per graph partition.
    fn follow(
        &mut self,
        arguments: &Self::Arguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
