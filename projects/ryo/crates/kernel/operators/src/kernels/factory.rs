//! Connect the recipe binder and execution policies chosen by the caller.
use super::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use super::concepts::recipe_binding::interface::RecipeBindingServicePort;
use super::interface::KernelsServicePort;
use super::service::KernelsService;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Use the installed binder for preparation and each subsequent execution.
pub fn new<S, I, Recipes, Policies>(
    instruments: I,
    recipes: Recipes,
    policies: Policies,
) -> impl KernelsServicePort<S, Selection = Recipes::Selection>
where
    S: WorkerTablesServicePort,
    I: Instruments,
    Recipes: RecipeBindingServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync>,
    Policies: ExecutionPoliciesServicePort,
{
    KernelsService::new(instruments, recipes, policies)
}
