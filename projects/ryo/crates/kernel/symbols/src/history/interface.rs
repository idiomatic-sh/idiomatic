//! Publish and read retained dictionary history.
use super::types::{HistoryPart, WriterLine};
use crate::lookup::types::{FragmentHistory, SpellingHash, TextBytes, TextLookup, VisibleSlots};
use instrumentation::Instruments as InstrumentationInstruments;
/// Maintain the immutable indexes of a dictionary branch.
///
/// A publisher and its reader must agree on the membership representation.
/// Iterate over a part for ordinary IDs and borrowed spellings in unspecified order.
/// A segment-only publisher can return `(prior, part).into()` and its reader can
/// iterate over the retained parts. Never expose IDs at or above the visibility limit.
pub trait HistoryServicePort: Clone + Send + Sync + 'static {
    /// Selected by the composition root.
    type Instruments: InstrumentationInstruments;
    /// Seal a completed suffix without exposing future IDs from another branch.
    fn publish_history(
        &self,
        prior: &FragmentHistory,
        part: HistoryPart<'_>,
        line: WriterLine,
    ) -> FragmentHistory;
    /// Probe membership up to this branch's visible prefix.
    fn historical_find(
        &self,
        history: &FragmentHistory,
        text: TextBytes<'_>,
        hash: SpellingHash,
        limit: VisibleSlots,
    ) -> TextLookup;
}
