//! Cache prepared worker steps and release temporary results.
use crate::frame_owner::types::FrameLoan;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain worker-local steps and manage intermediate results during evaluation.
pub trait WorkerRecipeServicePort {
    /// The observer installed by the caller.
    type Kit: Instruments;
    /// Borrow the selected worker observer for the duration of each session.
    fn observer(&self) -> &Self::Kit;
    /// Borrow this worker and one frame together for a sequence of recipe operations.
    type Session<'a, S>: RecipeSessionServicePort<S>
        + From<(&'a Self, FrameLoan<&'a mut FileBuffers<S>>)>
    where
        Self: 'a,
        S: Tables + 'a;
}
