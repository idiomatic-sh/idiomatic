//! Select the recipe policy independently of the worker table store.
use super::interface::WorkerRecipeServicePort;
use super::service::WorkerRecipeService;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Bind the observer before a worker opens its first frame.
pub fn new<I>(
    instruments: I,
    writers: impl WritersServicePort + Clone + Send + Sync,
) -> impl WorkerRecipeServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    WorkerRecipeService::new(instruments, writers)
}
