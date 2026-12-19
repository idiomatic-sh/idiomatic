//! Manage the measured lifetime of one worker's reusable file buffers.

use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;

/// A reset policy supplied to an admitted reader.
pub(crate) trait BuffersServicePort: Clone + Send + Sync + 'static {
    /// Each worker binds its state before the first file.
    type Storage<B: Send + 'static>: WalkScratchServicePort + AsMut<B> + From<(Self, B, fn(&mut B))>;
    /// Measure one reset using the worker’s selected observer.
    fn measure_reset(&self) -> impl Drop + '_;
}
