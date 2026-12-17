//! Internal membership operation for prehashed spellings.
use crate::history::types::HistoryPart;
use crate::lookup::types::{DictionaryView, FragmentHistory, SpellingHash, TextBytes, TextLookup};

/// Reuse the fingerprint computed for insertion during the preceding membership check.
pub trait ProbeServicePort {
    /// Seal the next block through the same history used to probe ordinary membership.
    fn publish_history(&self, part: HistoryPart<'_>) -> FragmentHistory;
    /// Check the spelling bytes, including on a hash collision.
    fn probe(
        &self,
        words: DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup;
}
