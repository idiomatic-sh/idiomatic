//! Bind the chosen scalar policy, recorder and active dictionary for one scan.
use super::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use instrumentation::Instruments;

/// Borrow each dependency without cloning or allocating row state.
pub(crate) fn new<'a>(
    kit: &'a impl Instruments,
    items: &'a impl ScalarSelectionServicePort,
    binder: &'a impl crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort,
    words: &'a mut impl ScalarWordsServicePort,
) -> impl ScalarEvaluationServicePort + 'a {
    super::service::ScalarEvaluationService::new(kit, items, binder, words)
}
