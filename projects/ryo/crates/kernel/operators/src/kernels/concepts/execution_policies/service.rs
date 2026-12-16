//! Immutable, independently selected execution policies.
use super::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;

/// The policy set retained by a worker.
#[derive(Clone)]
pub(super) struct ExecutionPoliciesService<Evaluator, Resolver, Native, Order, Scans, Writers> {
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
impl<Evaluator, Resolver, Native, Order, Scans, Writers>
    ExecutionPoliciesService<Evaluator, Resolver, Native, Order, Scans, Writers>
{
    /// Preserve the selected instances across step borrows.
    pub(super) const fn new(
        evaluator: Evaluator,
        resolver: Resolver,
        native: Native,
        order: Order,
        scans: Scans,
        writers: Writers,
    ) -> Self {
        Self {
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
    Evaluator: EvaluateServicePort + Clone + Send + Sync,
    Resolver: InputsServicePort + Clone + Send + Sync,
    Native: NativeKeyedServicePort + Clone + Send + Sync,
    Order: SelectOrderServicePort + Clone + Send + Sync,
    Scans: ScanBindingsServicePort + Clone + Send + Sync,
    Writers: WritersServicePort + Clone + Send + Sync,
> ExecutionPoliciesServicePort
    for ExecutionPoliciesService<Evaluator, Resolver, Native, Order, Scans, Writers>
{
    type Evaluator = Evaluator;
    fn evaluator(&self) -> &Evaluator {
        &self.evaluator
    }
    type Resolver = Resolver;
    fn resolver(&self) -> &Resolver {
        &self.resolver
    }
    type Native = Native;
    fn native(&self) -> &Native {
        &self.native
    }
    type Order = Order;
    fn order(&self) -> &Order {
        &self.order
    }
    type Scans = Scans;
    fn scans(&self) -> &Scans {
        &self.scans
    }
    type Writers = Writers;
    fn writers(&self) -> &Self::Writers {
        &self.writers
    }
}
