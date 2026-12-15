//! Publish and read retained dictionary history.
use super::types::WriterLine;
use crate::lookup::types::{
    FragmentHistory, SpellingHash, SymbolSlots, TextBytes, TextId, VisibleSlots,
};
use instrumentation::Instruments as InstrumentationInstruments;
use std::sync::Arc;
/// Maintain the immutable indexes of a dictionary branch.
pub(crate) trait HistoryServicePort: Clone + Send + Sync + 'static {
    /// Selected by the composition root.
    type Instruments: InstrumentationInstruments;
    /// Seal a completed suffix without exposing future IDs from another branch.
    fn publish_history(
        &self,
        prior: &FragmentHistory,
        part: &Arc<SymbolSlots>,
        line: WriterLine,
    ) -> FragmentHistory;
    /// Probe membership up to this branch's visible prefix.
    fn historical_find(
        &self,
        history: &FragmentHistory,
        text: TextBytes<'_>,
        hash: SpellingHash,
        limit: VisibleSlots,
    ) -> Option<TextId>;
}
