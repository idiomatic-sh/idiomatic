//! Internal membership operation for prehashed spellings.
use crate::lookup::types::{DictionaryView, SpellingHash, TextBytes, TextLookup};

/// Reuse the fingerprint computed for insertion during the preceding membership check.
pub(crate) trait ProbeServicePort {
    /// Check the spelling bytes, including on a hash collision.
    fn probe(
        &self,
        words: DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup;
}
