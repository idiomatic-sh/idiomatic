//! Operations for patterns during witness preparation.
use super::types::PatternMatch;
use super::types::{CompiledPattern, PatternKey, PatternText};
use crate::screen::concepts::compile::types::{PatternSlot, Polarity, WitnessProgram};
use ryo_operators::prepare::types::StepTest;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_tree::tree_read::types::Presence;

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
    /// Extracts a [`PatternKey`] from a static `StepTest` when it uses glob, regex, or bound matching.
    #[must_use = "Compile the returned PatternKey into the WitnessProgram pattern table."]
    fn build_pattern_key(&self, test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey>;
    /// Appends the exact finite set of literal spellings matched by a wildcard-free glob or a single
    /// non-nested ASCII brace alternation `prefix{a,b}suffix` onto `out`.
    #[must_use = "Inspect Presence to decide whether direct exact matching applies."]
    fn push_plain_glob_bytes(&self, raw: TextBytes<'_>, out: &mut Vec<PatternText>) -> Presence;
}
