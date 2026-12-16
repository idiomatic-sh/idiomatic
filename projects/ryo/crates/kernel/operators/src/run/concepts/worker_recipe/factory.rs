//! Select the recipe policy independently of the worker table store.
use super::interface::WorkerRecipeServicePort;
use super::service::WorkerRecipeService;
use instrumentation::Instruments;

/// Bind the observer before a worker opens its first frame.
pub fn new<I>(instruments: I) -> impl WorkerRecipeServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    WorkerRecipeService::new(instruments)
}
