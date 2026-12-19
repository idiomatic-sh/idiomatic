//! Bind the native evaluator to the selected scalar functions and glob compiler.
use super::interface::{EvaluationBindingServicePort, EvaluatorConstructorServicePort};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::compare::types::{BoundComparison, Function, PredicateOutcome};
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextBytes;

/// Own the native implementation's dependencies across file changes.
#[derive(Clone, Debug)]
pub(super) struct EvaluationBindingService<S, G, I> {
    /// Selected evaluator, including its recorder and function mapping.
    worker: S,
    /// Compiler for dynamic glob expressions.
    globs: G,
    /// Attribute binding separately from the borrowed evaluator.
    instruments: I,
}
impl<S: ScalarWorkerServicePort, G: GlobMatchingServicePort, I: Instruments>
    EvaluationBindingService<S, G, I>
{
    /// Configure one reusable native evaluator.
    pub(super) const fn new(worker: S, globs: G, instruments: I) -> Self {
        Self {
            worker,
            globs,
            instruments,
        }
    }
}
impl<S, G, I: Instruments> ObservationServicePort for EvaluationBindingService<S, G, I> {
    type Kit = I;
    fn operation_observer(&self) -> &Self::Kit {
        &self.instruments
    }
}
impl<S: ScalarWorkerServicePort, G, I> ScalarBindingsServicePort
    for EvaluationBindingService<S, G, I>
{
    type Selection = S::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.worker.selected_functions()
    }
}
impl<S, G: GlobMatchingServicePort, I> GlobCompilerServicePort
    for EvaluationBindingService<S, G, I>
{
    fn glob_compiler(&self) -> &impl GlobMatchingServicePort {
        &self.globs
    }
}
impl<S: ScalarWorkerServicePort, G: GlobMatchingServicePort, I: Instruments>
    ExpressionBindingServicePort for EvaluationBindingService<S, G, I>
{
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.bind_literal(function, right)
    }
    fn evaluate_bound(
        &self,
        comparison: &BoundComparison,
        text: TextBytes<'_>,
    ) -> PredicateOutcome {
        PredicateOutcome::from((comparison, text))
    }
}
impl<S: ScalarWorkerServicePort, G: GlobMatchingServicePort, I: Instruments>
    EvaluationBindingServicePort for EvaluationBindingService<S, G, I>
{
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        move |words| {
            self.instruments.measure_leaf(
                concat!(module_path!(), stringify!(::), stringify!(evaluation)).into(),
                || S::Session::from((self.worker.scalar_policy(), words, self)),
            )
        }
    }
}
