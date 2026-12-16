//! Choose the predicates and scalar vocabulary used for early emptiness.
use super::service::DecisionService;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::stops::concepts::decision::interface::DecisionServicePort;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use instrumentation::Instruments;

/// Retain the evaluator, read-only probes and observer across files.
pub fn new<E, I>(
    evaluation: E,
    sets: impl SetsBindingServicePort + Clone,
    instruments: I,
) -> impl DecisionServicePort<Selection = E::Selection> + ObservationServicePort<Kit = I> + Clone
where
    I: Instruments,
    E: EvaluationBindingServicePort + ScalarBindingsServicePort + Clone + Send + Sync,
{
    DecisionService::new(evaluation, sets, instruments)
}
