//! Bind the chosen scalar policy, recorder and active dictionary for one scan.
use super::service::ScalarEvaluationService;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use instrumentation::Instruments;

/// Borrow each dependency without cloning or allocating row state.
pub(crate) fn new<'a>(
    kit: &'a impl Instruments,
    items: &'a impl ScalarSelectionServicePort,
    binder: &'a impl ExpressionBindingServicePort,
    words: &'a mut impl ScalarWordsServicePort,
) -> impl ScalarValuesServicePort + 'a {
    ScalarEvaluationService::new(kit, items, binder, words)
}
