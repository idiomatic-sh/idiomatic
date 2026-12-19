//! Retain the execution collaborators selected by the caller.
use super::interface::DispatchPolicies;
use super::interface::ExecutionPoliciesServicePort;
use super::service::ExecutionPoliciesService;
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::kernels::concepts::execute::interface::ExecuteServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Bind the worker policies once before the first step.
///
/// The associated types are the supplied policies, so callers can retain their
/// worker-specific contracts while borrowing through the policy set.
/// The caller selects the instruments of each policy. Pass clones of the same
/// worker recorder to all factories to collect one complete trace.
pub fn new<
    I,
    Evaluator,
    Resolver,
    Native,
    Order,
    Activation,
    Standard,
    Execution,
    Restricted,
    Paths,
    Seeded,
    Scans,
    Writers,
>(
    instruments: I,
    evaluator: Evaluator,
    resolver: Resolver,
    native: Native,
    dispatch: DispatchPolicies<Order, Activation, Standard, Execution, Restricted, Paths, Seeded>,
    scans: Scans,
    writers: Writers,
) -> impl ExecutionPoliciesServicePort<
    Evaluator = Evaluator,
    Resolver = Resolver,
    Native = Native,
    Order = Order,
    Activation = Activation,
    Standard = Standard,
    Execution = Execution,
    Restricted = Restricted,
    Paths = Paths,
    Seeded = Seeded,
    Scans = Scans,
    Writers = Writers,
>
where
    I: Instruments,
    Evaluator: NodePublicationServicePort + Clone + Send + Sync,
    Resolver: InputsServicePort + Clone + Send + Sync,
    Native: NativeKeyedServicePort + Clone + Send + Sync,
    Order: SelectOrderServicePort + Clone + Send + Sync,
    Activation: ActiveKernelServicePort,
    Standard: ExecuteServicePort,
    Execution: ExecutionBindingServicePort,
    Restricted: RestrictedBindingServicePort,
    Paths: SelectionPathsBindingServicePort,
    Seeded: SeededProjectionBindingServicePort,
    Scans: ScanBindingsServicePort + Clone + Send + Sync,
    Writers: WritersServicePort + Clone + Send + Sync,
{
    ExecutionPoliciesService::new(
        instruments,
        evaluator,
        resolver,
        native,
        dispatch,
        scans,
        writers,
    )
}
