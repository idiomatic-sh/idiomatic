//! A single execution retains exclusive access to the worker up to publication or rollback.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;

/// A single execution retains exclusive access to the worker up to publication or rollback.
pub(crate) trait KernelExecutionServicePort {
    /// Resolve the prepared step and balance any outstanding probes on failure.
    fn execute(self, step: &PreparedStep) -> Result<(), OperatorFault>;
}
