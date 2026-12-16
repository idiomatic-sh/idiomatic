//! Select the worker's frame installation policy.
use super::interface::NodePublicationServicePort;
use super::service::NodePublicationService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use instrumentation::Instruments;

/// Record installations with the worker's observer.
pub fn new<I, W>(
    instruments: I,
    recipes: W,
) -> impl NodePublicationServicePort<Recipes = W> + ObservationServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    W: WorkerRecipeServicePort + Clone + Send + Sync,
{
    NodePublicationService::new(instruments, recipes)
}
