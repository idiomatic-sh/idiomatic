//! Associated policies of a worker, independent of its invocation lifetime.
use super::interface::WorkerPoliciesServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;

/// Scans installed by the composition root.
type Scans<W> = <<W as WorkerPoliciesServicePort>::Policies as ExecutionPoliciesServicePort>::Scans;
/// The chosen traversal for syntax hierarchy operations.
pub(crate) type Hierarchy<W> = <Scans<W> as ScanBindingsServicePort>::Axis;
/// Selection for a single source and its scratch.
pub(crate) type Unary<W> = <Scans<W> as ScanBindingsServicePort>::Unary;
/// Output policy for the same worker.
pub(crate) type WorkerWriters<W> =
    <<W as WorkerPoliciesServicePort>::Policies as ExecutionPoliciesServicePort>::Writers;
