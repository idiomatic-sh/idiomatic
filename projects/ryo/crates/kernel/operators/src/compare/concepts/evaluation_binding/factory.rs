//! Select the native worker evaluator at the application boundary.
use super::interface::EvaluationBindingServicePort;
use super::service::EvaluationBindingService;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Reuse this selection in comparison, file stops and kernel scans.
pub fn new<I, Fns>(
    items: Fns,
    globs: impl GlobMatchingServicePort + Clone,
    instruments: I,
) -> impl EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection = Fns>
+ GlobCompilerServicePort
+ ExpressionBindingServicePort
+ ObservationServicePort<Kit = I>
+ Clone
where
    I: Instruments,
    Fns: ScalarSelectionServicePort + Clone,
{
    EvaluationBindingService::new(items, globs, instruments)
}
