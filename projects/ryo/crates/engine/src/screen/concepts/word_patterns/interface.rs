//! Operations for patterns during witness preparation.
use super::types::PatternMatch;
use super::types::{CompiledPattern, PatternKey};
use crate::screen::concepts::compile::types::{PatternSlot, Polarity, WitnessProgram};
use ryo_symbols::lookup::types::TextBytes;
/// Caller-selected pattern compiler for one screening scope.
pub trait WordPatternsServicePort: Send + Sync {
    /// Evaluate compiled word predicates without re-binding.
    fn test_pattern(&self, pattern: &CompiledPattern, text: TextBytes<'_>) -> PatternMatch;
    /// Evaluate compiled word predicates without re-binding.
    fn match_bytes_direct(
        &self,
        program: &WitnessProgram,
        pattern_slot: PatternSlot,
        bytes: TextBytes<'_>,
        polarity: Polarity,
    ) -> PatternMatch;
    /// Looks up or initializes the compiled matcher for `key`, releasing the memo lock before compiling.
    #[must_use = "Use the compiled pattern to evaluate witnesses or invalidate certificates."]
    fn compile(&self, key: &PatternKey) -> CompiledPattern;
}
