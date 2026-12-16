//! Policy ownership is independent of the ability to start a kernel.
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::traversal_binding::interface::TraversalBindingServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;

/// Retain the worker-selected graph for every invocation and every nested scan.
pub(crate) trait WorkerPoliciesServicePort:
    TraversalBindingServicePort + OutputBindingServicePort
{
    /// Scan policies shared by the planner and the selected execution.
    type Scans: ScanBindingsServicePort;
    /// Writer policy used by the same execution.
    type Writers: WritersServicePort;
    /// The evaluation and dispatch policies supplied at construction.
    type Policies: ExecutionPoliciesServicePort<Scans = Self::Scans, Writers = Self::Writers>;
    /// The same policies serve all borrows of this worker.
    fn policies(&self) -> &Self::Policies;
}
