//! Immutable, independently selected execution policies.
use super::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// The policy set retained by a worker.
#[derive(Clone)]
pub(super) struct ExecutionPoliciesService<I, Evaluator, Resolver, Native, Order, Scans, Writers> {
    /// Recorder selected by the worker composition root.
    instruments: I,
    /// Install completed node values.
    evaluator: Evaluator,
    /// Resolve a source before requesting upstream execution.
    resolver: Resolver,
    /// Select the native bucket probe.
    native: Native,
    /// Choose the evaluation order of paired inputs.
    order: Order,
    /// Selected physical scan services.
    scans: Scans,
    /// Output policy for selection and single-input kernels.
    writers: Writers,
}
impl<I: Instruments, Evaluator, Resolver, Native, Order, Scans, Writers>
    ExecutionPoliciesService<I, Evaluator, Resolver, Native, Order, Scans, Writers>
{
    /// Preserve the selected instances across step borrows.
    pub(super) const fn new(
        instruments: I,
        evaluator: Evaluator,
        resolver: Resolver,
        native: Native,
        order: Order,
        scans: Scans,
        writers: Writers,
    ) -> Self {
        Self {
            instruments,
            evaluator,
            resolver,
            native,
            order,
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
    Scans: ScanBindingsServicePort + Clone + Send + Sync,
    Writers: WritersServicePort + Clone + Send + Sync,
> ExecutionPoliciesServicePort
    for ExecutionPoliciesService<I, Evaluator, Resolver, Native, Order, Scans, Writers>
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
        &self.order
    }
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
