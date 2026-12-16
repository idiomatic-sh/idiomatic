//! Persist completed outputs in their declared scope.
use crate::prepare::types::StepScope;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::types::FileBuffers;
use crate::run::types::Publication;
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Store a worker result in its request or file frame.
pub trait EvaluateServicePort {
    /// The recipe policy selected for this worker.
    type Recipes: WorkerRecipeServicePort;
    /// Lend the policy without cloning it or rebuilding worker state.
    fn recipes(&self) -> &Self::Recipes;
    /// Keep the node result in its declared scope.
    /// Overwriting an already-populated slot (e.g. a worklist re-seed) advances `known_epoch` in O(1).
    fn install<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        node: PlanNodeId,
        publication: Publication<S::Table>,
        scope: StepScope,
    ) where
        S: Tables;
}

/// A short-lived borrow of the selected evaluator's recipe policy and current frame.
pub(crate) type RecipeSession<'a, E, S> =
    <<E as EvaluateServicePort>::Recipes as WorkerRecipeServicePort>::Session<'a, S>;
