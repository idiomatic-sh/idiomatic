//! Retain the four collaborators selected by the caller.
use super::interface::ExecutionPoliciesServicePort;
use super::service::ExecutionPoliciesService;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;

/// Bind the worker policies once before the first step.
///
/// The caller selects the instruments of each policy. Pass clones of the same
/// worker recorder to all four factories to collect one complete trace.
pub fn new<Evaluator, Resolver, Native, Order>(
    evaluator: Evaluator,
    resolver: Resolver,
    native: Native,
    order: Order,
) -> impl ExecutionPoliciesServicePort
where
    Evaluator: EvaluateServicePort + Clone + Send + Sync,
    Resolver: InputsServicePort + Clone + Send + Sync,
    Native: NativeKeyedServicePort + Clone + Send + Sync,
    Order: SelectOrderServicePort + Clone + Send + Sync,
{
    ExecutionPoliciesService::new(evaluator, resolver, native, order)
}
