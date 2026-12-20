//! Choose the predicates and scalar vocabulary used for early emptiness.
use super::service::DecisionService;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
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
    E: EvaluationBindingServicePort
        + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
        + Clone
        + Send
        + Sync,
{
    DecisionService::new(evaluation, sets, instruments)
}
