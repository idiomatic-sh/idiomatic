//! Policy ownership is independent of the ability to start a kernel.
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;

/// Retain the worker-selected graph for every invocation and every nested scan.
pub(crate) trait WorkerPoliciesServicePort {
    /// The evaluation and dispatch policies supplied at construction.
    type Policies: ExecutionPoliciesServicePort;
    /// The same policies serve all borrows of this worker.
    fn policies(&self) -> &Self::Policies;
}
