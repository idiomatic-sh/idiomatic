//! Configure worker execution once at the edge.
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;

/// Only the dispatch owner can open a new execution.
pub trait ExecutionPoliciesServicePort: StepPoliciesServicePort {
    /// Worker-selected execution binding policy.
    type Execution: ExecutionBindingServicePort;
    /// Borrow this worker's execution binding policy.
    fn execution(&self) -> &Self::Execution;
}

/// Choices for planning and executing prepared steps.
#[derive(Clone, Debug)]
pub struct DispatchPolicies<Order, Activation, Standard, Execution, Restricted, Paths, Seeded> {
    /// Select the evaluation order of paired inputs.
    pub order: Order,
    /// Wrap a step in the selected activation policy.
    pub activation: Activation,
    /// Bind standard operations to the caller-selected traversal policy.
    pub standard: Standard,
    /// Select execution binding before the first file.
    pub execution: Execution,
    /// Select restricted before the first file.
    pub restricted: Restricted,
    /// Select selection paths before the first file.
    pub paths: Paths,
    /// Select seeded projection before the first file.
    pub seeded: Seeded,
}
