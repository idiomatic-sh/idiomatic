//! Select the worker's frame installation policy.
use super::interface::EvaluateServicePort;
use super::service::EvaluateService;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use instrumentation::Instruments;

/// Record installations with the worker's observer.
pub fn new<I, W>(
    instruments: I,
    recipes: W,
) -> impl EvaluateServicePort<Recipes = W> + Clone + Send + Sync
where
    I: Instruments,
    W: WorkerRecipeServicePort + Clone + Send + Sync,
{
    EvaluateService::new(instruments, recipes)
}
