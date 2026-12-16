//! Borrow the selected function mapping and recorder for each live file.
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
/// Select the worker once. Its file sessions borrow the same recorder and function mapping.
pub trait ScalarWorkerServicePort:
    ObservationServicePort + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
{
    /// References retained by the chosen evaluator.
    type Policy<'a>
    where
        Self: 'a;
    /// Lend this worker's configuration without cloning it.
    fn scalar_policy(&self) -> Self::Policy<'_>;
    /// Active evaluator borrowing this worker, the binding policy and the current file.
    type Session<'a, B, W>: ScalarEvaluationServicePort
        + ObservationServicePort<Kit = Self::Kit>
        + ScalarBindingsServicePort<Selection = Self::Selection>
        + From<(Self::Policy<'a>, &'a mut W, &'a B)>
        + 'a
    where
        Self: 'a,
        B: ExpressionBindingServicePort + 'a,
        W: ScalarWordsServicePort + 'a;
}
