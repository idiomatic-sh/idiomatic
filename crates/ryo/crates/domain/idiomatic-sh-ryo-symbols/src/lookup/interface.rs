//! Read a frozen dictionary or a live layer.

use super::types::{TextBytes, TextCount, TextId, TextLookup};

/// Stable text IDs and spellings in a single dictionary.
pub trait Lookup {
    /// Count every slot, including reserved slots.
    fn count(&self) -> TextCount;
    /// Look up an ordinary spelling without inserting it.
    fn find(&self, text: TextBytes<'_>) -> TextLookup;
    /// Borrow the slot's spelling. Beyond the end, return an empty view.
    fn text(&self, id: TextId) -> TextBytes<'_>;
}
