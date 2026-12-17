//! Immutable, independently selected execution policies.
use super::interface::DispatchPolicies;
use super::interface::ExecutionPoliciesServicePort;
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::kernels::concepts::execute::interface::ExecuteServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// The policy set retained by a worker.
#[derive(Clone)]
pub(super) struct ExecutionPoliciesService<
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
> {
    /// Recorder selected by the worker composition root.
    instruments: I,
    /// Install completed node values.
    evaluator: Evaluator,
    /// Resolve a source before requesting upstream execution.
    resolver: Resolver,
    /// Select the native bucket probe.
    native: Native,
    /// Choose the evaluation order of paired inputs.
    dispatch: DispatchPolicies<Order, Activation, Standard, Execution, Restricted, Paths, Seeded>,
    /// Selected physical scan services.
    scans: Scans,
    /// Output policy for selection and single-input kernels.
    writers: Writers,
}
impl<
    I: Instruments,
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
>
    ExecutionPoliciesService<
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
    >
{
    /// Preserve the selected instances across step borrows.
    pub(super) const fn new(
        instruments: I,
        evaluator: Evaluator,
        resolver: Resolver,
        native: Native,
        dispatch: DispatchPolicies<
            Order,
            Activation,
            Standard,
            Execution,
            Restricted,
            Paths,
            Seeded,
        >,
        scans: Scans,
        writers: Writers,
    ) -> Self {
        Self {
            instruments,
            evaluator,
            resolver,
            native,
            dispatch,
            scans,
            writers,
        }
    }
}
impl<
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
> ExecutionPoliciesServicePort
    for ExecutionPoliciesService<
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
    >
{
    type Execution = Execution;
    fn execution(&self) -> &Execution {
        &self.dispatch.execution
    }
}
impl<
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
> StepPoliciesServicePort
    for ExecutionPoliciesService<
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
    >
{
    type Evaluator = Evaluator;
    fn evaluator(&self) -> &Self::Evaluator {
        &self.evaluator
    }
    type Resolver = Resolver;
    fn resolver(&self) -> &Self::Resolver {
        &self.resolver
    }
    type Native = Native;
    fn native(&self) -> &Self::Native {
        &self.native
    }
    type Order = Order;
    fn order(&self) -> &Self::Order {
        &self.dispatch.order
    }
    type Activation = Activation;
    fn activation(&self) -> &Activation {
        &self.dispatch.activation
    }
    type Standard = Standard;
    fn standard_dispatch(&self) -> &Standard {
        &self.dispatch.standard
    }
    type Restricted = Restricted;
    fn restricted(&self) -> &Restricted {
        &self.dispatch.restricted
    }
    type Paths = Paths;
    fn paths(&self) -> &Paths {
        &self.dispatch.paths
    }
    type Seeded = Seeded;
    fn seeded(&self) -> &Seeded {
        &self.dispatch.seeded
    }
}
impl<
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
> PhysicalBindingsServicePort
    for ExecutionPoliciesService<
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
    >
{
    type Scans = Scans;
    fn scans(&self) -> &Self::Scans {
        &self.scans
    }
    type Writers = Writers;
    fn writers(&self) -> &Self::Writers {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::writers)).into(),
            || &self.writers,
        )
    }
}
