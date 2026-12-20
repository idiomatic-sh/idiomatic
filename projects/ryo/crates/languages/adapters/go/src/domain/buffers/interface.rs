//! Manage the measured lifetime of one worker's reusable file buffers.

use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Instruments, PointName};

/// A reset policy supplied to an admitted reader.
pub(crate) trait BuffersServicePort: Clone + Send + Sync + 'static {
    /// Observer selected at worker admission.
    type Instruments: Instruments;
    /// Each worker binds its state before the first file.
    type Storage<B: Send + 'static>: WalkScratchServicePort + AsMut<B> + From<(Self, B, fn(&mut B))>;
    /// Return the worker's selected observer.
    fn instruments(&self) -> &Self::Instruments;
    /// Return the measurement point for resets.
    fn reset_point(&self) -> PointName;
}
