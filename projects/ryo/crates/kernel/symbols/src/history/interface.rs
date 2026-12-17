//! Publish and read retained dictionary history.
use super::types::HistoryPart;
use crate::lookup::types::{FragmentHistory, SpellingHash, TextBytes, TextLookup, VisibleSlots};
use instrumentation::Instruments as InstrumentationInstruments;
/// Maintain the immutable indexes of a dictionary branch.
///
/// A publisher and its reader must agree on the membership representation.
/// Only the crate's writer supplies the parent and its next sealed block together.
/// External readers cannot resubmit a borrowed block as a new publication.
/// A segment-only publisher can return `part.into()` and its reader can
/// iterate over the retained parts. Never expose IDs at or above the visibility limit.
///
/// ```compile_fail,E0308
/// use ryo_symbols::history::{interface::HistoryServicePort, types::HistoryParts};
/// use ryo_symbols::lookup::types::FragmentHistory;
///
/// fn republish(index: &impl HistoryServicePort, prior: &FragmentHistory) {
///     if let Some(old) = HistoryParts::from(prior).next() {
///         let _duplicate = index.publish_history(old);
///     }
/// }
/// ```
pub trait HistoryServicePort: Clone + Send + Sync + 'static {
    /// Selected by the composition root.
    type Instruments: InstrumentationInstruments;
    /// Seal a completed suffix without exposing future IDs from another branch.
    fn publish_history(&self, part: HistoryPart<'_>) -> FragmentHistory;
    /// Probe membership up to this branch's visible prefix.
    fn historical_find(
        &self,
        history: &FragmentHistory,
        text: TextBytes<'_>,
        hash: SpellingHash,
        limit: VisibleSlots,
    ) -> TextLookup;
}
