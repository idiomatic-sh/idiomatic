//! Worker policies borrowed by each live execution.
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::kernels::concepts::execute::interface::ExecuteServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;

/// A worker uses the same collaborators throughout recursive evaluation.
pub trait ExecutionPoliciesServicePort: PhysicalBindingsServicePort {
    /// Install completed node values.
    type Evaluator: NodePublicationServicePort;
    /// Install completed node values.
    fn evaluator(&self) -> &Self::Evaluator;
    /// Resolve a source before requesting upstream execution.
    type Resolver: InputsServicePort;
    /// Resolve a source before requesting upstream execution.
    fn resolver(&self) -> &Self::Resolver;
    /// Select the native bucket probe.
    type Native: NativeKeyedServicePort;
    /// Select the native bucket probe.
    fn native(&self) -> &Self::Native;
    /// Choose the evaluation order of paired inputs.
    type Order: SelectOrderServicePort;
    /// Choose the evaluation order of paired inputs.
    fn order(&self) -> &Self::Order;
    /// Apply one activation policy across all worker invocations.
    type Activation: ActiveKernelServicePort;
    /// Borrow the activation policy selected by the edge.
    fn activation(&self) -> &Self::Activation;
    /// Standard prepared steps, including multi-reader traversals.
    type Standard: ExecuteServicePort;
    /// Borrow the selected standard dispatch for this step.
    fn standard_dispatch(&self) -> &Self::Standard;
}

/// Choices for planning and executing prepared steps.
#[derive(Clone, Debug)]
pub struct DispatchPolicies<Order, Activation, Standard> {
    /// Select the evaluation order of paired inputs.
    pub order: Order,
    /// Wrap a step in the selected activation policy.
    pub activation: Activation,
    /// Bind standard operations to the caller-selected traversal policy.
    pub standard: Standard,
}
