//! Lazy scan over distinct words in a column.

use crate::screen::concepts::witness_run::types::BitHit;
use ryo_symbols::lookup::types::TextId;

/// Lazy scan over distinct words in a column.
pub(crate) trait DistinctWords {
    /// Advances the scan until the next unseen `TextId` is discovered.
    fn next_distinct(&mut self, column: &[TextId]) -> Option<TextId>;
    /// Tests whether `target` appears anywhere in `column`, scanning lazily on demand.
    #[must_use = "Inspect BitHit to determine whether the word occurs in this file."]
    fn contains_word(&mut self, column: &[TextId], target: TextId) -> BitHit;
}
