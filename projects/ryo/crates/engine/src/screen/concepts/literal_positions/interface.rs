//! Incremental index of literal occurrences.

use crate::screen::concepts::witness_run::types::WitnessBitMask;
use ryo_symbols::lookup::types::TextId;

/// Incremental index of literal occurrences.
pub(crate) trait LiteralPositions {
    /// Indexes any unindexed tail of `words` (skipping sentinel `TextId(0)` internal AST positions)
    /// and returns all tree positions holding `target`.
    #[must_use = "Use the returned WitnessBitMask as the positions matching this literal."]
    fn positions_of(&mut self, target: TextId, words: &[TextId]) -> WitnessBitMask;
}
