//! Worker policies borrowed by each live execution.
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;

/// A worker uses the same collaborators throughout recursive evaluation.
pub trait ExecutionPoliciesServicePort: Clone + Send + Sync {
    /// Install completed node values.
    type Evaluator: EvaluateServicePort;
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
    /// Selected hierarchy implementation for this worker.
    type Axis: AxisBindingServicePort;
    /// Borrow the same hierarchy implementation across runs.
    fn hierarchy(&self) -> &Self::Axis;
}
