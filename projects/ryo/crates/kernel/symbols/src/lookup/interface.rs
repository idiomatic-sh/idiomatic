//! Read a live or immutable dictionary.
use super::types::{DictionaryView, TextBytes, TextCount, TextId, TextLookup};

/// Read ordinary and reserved dictionary slots without allocating.
pub trait LookupServicePort: Clone + Send + Sync + 'static {
    /// Count all assigned slots.
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount;
    /// Probe ordinary membership without adding a slot.
    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup;
    /// Borrow a slot's spelling. A missing ID returns an empty view.
    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a>;
}
