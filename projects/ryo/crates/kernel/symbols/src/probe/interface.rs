//! Internal membership operation for prehashed spellings.
use crate::history::interface::HistoryServicePort;
use crate::lookup::types::{DictionaryView, SpellingHash, TextBytes, TextLookup};

/// Reuse the fingerprint computed for insertion during the preceding membership check.
pub trait ProbeServicePort {
    /// Branch publication and membership must use the same history instance.
    type History: HistoryServicePort;
    /// The history selected when constructing this probe.
    fn history(&self) -> &Self::History;
    /// Check the spelling bytes, including on a hash collision.
    fn probe(
        &self,
        words: DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup;
}
