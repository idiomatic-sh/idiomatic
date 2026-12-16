//! Immutable, independently selected execution policies.
use super::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;

/// The policy set retained by a worker.
#[derive(Clone)]
pub(super) struct ExecutionPoliciesService<Evaluator, Resolver, Native, Order, Axis, Unary> {
    /// Install completed node values.
    evaluator: Evaluator,
    /// Resolve a source before requesting upstream execution.
    resolver: Resolver,
    /// Select the native bucket probe.
    native: Native,
    /// Choose the evaluation order of paired inputs.
    order: Order,
    /// Selected hierarchy traversal.
    hierarchy: Axis,
    /// Selected worker for single-input operations.
    unary: Unary,
}
impl<Evaluator, Resolver, Native, Order, Axis, Unary>
    ExecutionPoliciesService<Evaluator, Resolver, Native, Order, Axis, Unary>
{
    /// Preserve the selected instances across step borrows.
    pub(super) const fn new(
        evaluator: Evaluator,
        resolver: Resolver,
        native: Native,
        order: Order,
        hierarchy: Axis,
        unary: Unary,
    ) -> Self {
        Self {
            evaluator,
            resolver,
            native,
            order,
            hierarchy,
            unary,
        }
    }
}
impl<
    Evaluator: EvaluateServicePort + Clone + Send + Sync,
    Resolver: InputsServicePort + Clone + Send + Sync,
    Native: NativeKeyedServicePort + Clone + Send + Sync,
    Order: SelectOrderServicePort + Clone + Send + Sync,
    Axis: AxisBindingServicePort + Clone + Send + Sync,
    Unary: UnaryBindingServicePort + Clone + Send + Sync,
> ExecutionPoliciesServicePort
    for ExecutionPoliciesService<Evaluator, Resolver, Native, Order, Axis, Unary>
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
    type Unary = Unary;
    fn single_source(&self) -> &Unary {
        &self.unary
    }
    type Axis = Axis;
    fn hierarchy(&self) -> &Axis {
        &self.hierarchy
    }
}
