//! Select the scalar mapping and recorder shared by active file evaluators.
use super::service::ScalarEvaluationService;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use instrumentation::Instruments;

/// Choose the reusable scalar worker before opening any dictionaries.
pub fn new<I, F>(kit: I, items: F) -> impl ScalarWorkerServicePort<Kit = I, Selection = F> + Clone
where
    I: Instruments,
    F: ScalarSelectionServicePort + Clone,
{
    ScalarEvaluationService::new(kit, items)
}
