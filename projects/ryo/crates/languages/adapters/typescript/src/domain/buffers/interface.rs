//! Allocate storage once for an admitted worker.
use super::types::TypeScriptBuffers;
use ryo_language::Instruments;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
/// Bind each reader to its parser's cleanup policy.
pub(crate) trait BuffersServicePort: Clone + Send + Sync + 'static {
    /// Observer selected at worker admission.
    type Instruments: Instruments;
    /// Storage never escapes its worker.
    type Storage<P: Send + 'static>: WalkScratchServicePort
        + AsMut<TypeScriptBuffers<P>>
        + From<(Self, TypeScriptBuffers<P>, fn(&mut P))>;
    /// Measure resets with the observer selected at worker admission.
    fn instruments(&self) -> &Self::Instruments;
}
