//! Bind the native evaluator to the selected scalar functions and glob compiler.
use super::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::types::{BoundComparison, Function, PredicateOutcome};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextBytes;

/// Own the native implementation's dependencies across file changes.
#[derive(Clone, Debug)]
pub(super) struct EvaluationBindingService<I, F, G> {
    /// The selected function mapping.
    items: F,
    /// Compiler for dynamic glob expressions.
    globs: G,
    /// The same recorder used by the worker.
    instruments: I,
}

impl<I: Instruments, F: ScalarSelectionServicePort, G: GlobMatchingServicePort>
    EvaluationBindingService<I, F, G>
{
    /// Configure one reusable native evaluator.
    pub(super) const fn new(items: F, globs: G, instruments: I) -> Self {
        Self {
            items,
            globs,
            instruments,
        }
    }
}
impl<I: Instruments, F, G> ObservationServicePort for EvaluationBindingService<I, F, G> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I, F, G> ScalarBindingsServicePort for EvaluationBindingService<I, F, G> {
    type Selection = F;
    fn selected_functions(&self) -> &F {
        &self.items
    }
}
impl<I, F, G: GlobMatchingServicePort> GlobCompilerServicePort
    for EvaluationBindingService<I, F, G>
{
    fn glob_compiler(&self) -> &impl GlobMatchingServicePort {
        &self.globs
    }
}
impl<I: Instruments, F: ScalarSelectionServicePort, G: GlobMatchingServicePort>
    ExpressionBindingServicePort for EvaluationBindingService<I, F, G>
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
impl<I: Instruments, F: ScalarSelectionServicePort, G: GlobMatchingServicePort>
    EvaluationBindingServicePort for EvaluationBindingService<I, F, G>
{
    fn evaluation<'a, W>(
        &'a self,
    ) -> impl crate::compare::concepts::evaluation_binding::interface::EvaluatorConstructor<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        move |words| {
            self.instruments.measure_leaf(
                concat!(module_path!(), "::", stringify!(evaluation)).into(),
                || {
                    crate::compare::concepts::scalar_evaluation::factory::new(
                        &self.instruments,
                        &self.items,
                        self,
                        words,
                    )
                },
            )
        }
    }
}
