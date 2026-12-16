//! Choose the predicates and scalar vocabulary used for early emptiness.
use super::service::DecisionFactory;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use instrumentation::Instruments;

/// Retain the evaluator, read-only probes and observer across files.
pub fn new<E, I>(
    evaluation: E,
    sets: impl SetsBindingServicePort + Clone,
    instruments: I,
) -> impl StopFileServicePort<Selection = E::Selection> + ObservationServicePort<Kit = I> + Clone
where
    I: Instruments,
    E: EvaluationBindingServicePort + ScalarBindingsServicePort + Clone + Send + Sync,
{
    DecisionFactory::new(evaluation, sets, instruments)
}
