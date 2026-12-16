//! Bind the chosen scalar policy, recorder and active dictionary for one scan.
use super::interface::ScalarEvaluationServicePort;
use super::service::ScalarEvaluationService;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
#[cfg(test)]
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Borrow each dependency without cloning or allocating row state.
pub fn new<'a, I, F>(
    kit: &'a I,
    items: &'a F,
    binder: &'a impl ExpressionBindingServicePort,
    words: &'a mut impl ScalarWordsServicePort,
) -> impl ScalarEvaluationServicePort
+ ScalarBindingsServicePort<Selection = F>
+ ObservationServicePort<Kit = I>
+ 'a
where
    I: Instruments,
    F: ScalarSelectionServicePort,
{
    ScalarEvaluationService::new(kit, items, binder, words)
}

/// Expose internal value operations for native cache and ordering tests.
#[cfg(test)]
pub(crate) fn values<'a>(
    kit: &'a impl Instruments,
    items: &'a impl ScalarSelectionServicePort,
    binder: &'a impl ExpressionBindingServicePort,
    words: &'a mut impl ScalarWordsServicePort,
) -> impl ScalarValuesServicePort + 'a {
    ScalarEvaluationService::new(kit, items, binder, words)
}
