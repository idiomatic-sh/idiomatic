//! Bind caller-selected scalar evaluation and instrumentation to a comparison worker.
use super::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use super::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use super::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use super::interface::CompareServicePort;
use super::service::CompareService;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Use the supplied evaluator for file matching and row scans.
pub fn new<I, Fns>(
    evaluation: impl EvaluationBindingServicePort
    + ScalarBindingsServicePort<Selection = Fns>
    + GlobCompilerServicePort
    + Clone,
    instruments: I,
) -> impl CompareServicePort
+ EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection = Fns>
+ GlobCompilerServicePort
+ MatchBindingServicePort
+ ObservationServicePort<Kit = I>
+ Clone
where
    I: Instruments,
    Fns: ScalarSelectionServicePort + Clone,
{
    CompareService::new(evaluation, instruments)
}
