//! Select the native worker evaluator at the application boundary.
use super::interface::EvaluationBindingServicePort;
use super::service::EvaluationBindingService;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;

use instrumentation::Instruments;

/// Reuse the selected scalar worker in comparison, file stops and kernel scans.
pub fn new<S, I>(
    worker: S,
    globs: impl GlobMatchingServicePort + Clone,
    instruments: I,
) -> impl EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection = S::Selection>
+ GlobCompilerServicePort
+ ExpressionBindingServicePort
+ ObservationServicePort<Kit = I>
+ Clone
where
    S: ScalarWorkerServicePort + Clone,
    I: Instruments,
{
    EvaluationBindingService::new(worker, globs, instruments)
}
