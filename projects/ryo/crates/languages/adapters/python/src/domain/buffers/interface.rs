//! Manage the measured lifetime of one worker's reusable file buffers.

use crate::domain::model_view::types::PythonWalkScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;

/// Guard measuring one reset until dropped or finished.
pub(crate) trait ResetGuardServicePort {
    /// Complete the reset measurement.
    fn finish(self);
}

/// A reset policy supplied to an admitted reader.
pub(crate) trait BuffersServicePort: Clone + Send + Sync + 'static {
    /// Each worker binds its state before the first file.
    type Storage<B: Send + 'static>: WalkScratchServicePort + AsMut<B> + From<(Self, B, fn(&mut B))>;
    /// Admit a fresh parser scratch with the worker's measured reset policy.
    fn parser_scratch(&self) -> Self::Storage<PythonWalkScratch>;
    /// Measure one reset using the worker’s selected observer.
    fn measure_reset(&self) -> impl ResetGuardServicePort + '_;
}
