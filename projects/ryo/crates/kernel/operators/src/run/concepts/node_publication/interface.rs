//! Lend the selected publication policy to a worker frame.
use crate::frame_owner::types::FrameLoan;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Store a worker result in its request or file frame.
pub trait NodePublicationServicePort {
    /// The recipe policy selected for this worker.
    type Recipes: WorkerRecipeServicePort;
    /// Lend the policy without cloning it or rebuilding worker state.
    fn recipes(&self) -> &Self::Recipes;
    /// Lend the selected publisher exclusive access to the current frame.
    type Session<'a, S>: PublicationSessionServicePort<S>
        + From<(&'a Self, FrameLoan<&'a mut FileBuffers<S>>)>
    where
        Self: 'a,
        S: Tables + 'a;
}
