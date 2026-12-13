//! Swappable checks-pass contract.

use super::types::{
    BitHit, NeedMemoAnswer, PreparedTagProbe, SlotVerdict, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::compile::types::{NeedId, ScopeTag, WitnessProgram};
use ryo_symbols::TextId;
use ryo_table::{Count, Position};

use crate::screen::interface::ScreenFile;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use ryo_plan::BindingNumber;

/// The checks pass, swappable through `ScreenService::new`.
pub trait WitnessRun: Send + Sync {
    /// Evaluates witness programs after fact filling, keeping every `Skip` of `contents`.
    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile;
}

/// Membership and set algebra for witness positions.
pub(crate) trait PositionSet {
    /// Marks `position` present in the bitset.
    fn insert_position(&mut self, position: Position);
    /// Tests whether `position` is set in the bitset.
    #[must_use = "Inspect containment to test membership in a witness node set."]
    fn contains_position(&self, position: Position) -> BitHit;
    /// Reports whether any position is set in the bitset.
    #[must_use = "Check occupancy to decide whether a witness domain is empty."]
    fn has_any(&self) -> BitHit;
    /// Counts the number of set positions in the bitset.
    #[must_use = "Compare popcounts to choose the cheaper direction for lazy neighbor checks."]
    fn popcount(&self) -> Count;
    /// Computes the intersection of two bitsets.
    #[must_use = "Use the intersected WitnessBitMask as the result of Domain::Both."]
    fn intersect(&self, other: &Self) -> Self;
    /// Computes the union of two bitsets.
    #[must_use = "Use the unioned WitnessBitMask as the result of Domain::Either."]
    fn unite(&self, other: &Self) -> Self;
}

/// Lifetime of cached entries for one file.
pub(crate) trait FileCache {
    /// Discard entries at a file boundary, retaining scratch capacity.
    fn clear(&mut self);
    /// Discard entries and shrink oversized buffers.
    fn clear_and_shrink(&mut self);
}

/// Incremental index of literal occurrences.
pub(crate) trait LiteralPositions {
    /// Indexes any unindexed tail of `words` (skipping sentinel `TextId(0)` internal AST positions)
    /// and returns all tree positions holding `target`.
    #[must_use = "Use the returned WitnessBitMask as the positions matching this literal."]
    fn positions_of(&mut self, target: TextId, words: &[TextId]) -> WitnessBitMask;
}

/// Lazy scan over distinct words in a column.
pub(crate) trait DistinctWords {
    /// Advances the scan until the next unseen `TextId` is discovered.
    fn next_distinct(&mut self, column: &[TextId]) -> Option<TextId>;
    /// Tests whether `target` appears anywhere in `column`, scanning lazily on demand.
    #[must_use = "Inspect BitHit to determine whether the word occurs in this file."]
    fn contains_word(&mut self, column: &[TextId], target: TextId) -> BitHit;
}

/// Precision of a combined domain.
pub(crate) trait CombinePrecision {
    /// Combines two precisions; the result is `Exact` only when both operands are `Exact`.
    #[must_use = "Propagate the combined DomainPrecision to guard exact certification."]
    fn combine(self, other: Self) -> Self;
}

/// Lifetime of per-file witness memo tables.
pub(crate) trait WitnessScratch {
    /// Resets all file-local evaluation state while preserving `tag_cache` across files.
    fn reset_file(&mut self, need_count: Count, domain_count: Count, fact_count: Count);
    /// Releases per-file witness indexes and bitsets immediately after file evaluation, shrinking
    /// only buffers that grew past soft caps while preserving `tag_cache` across files.
    fn end_file_and_shrink(&mut self);
}

/// Prepare and reuse a predicate probe across subjects.
pub(crate) trait TagProbe {
    /// Precomputes the scope/predicate hash prefix and ensures slot storage is allocated once
    /// ahead of a word-matching loop.
    #[must_use = "Pass the PreparedTagProbe into TagSlotTable::probe_prepared inside word loops."]
    fn prepare(&mut self, scope: ScopeTag, predicate: Count) -> PreparedTagProbe;
    /// Probes the cache using a precomputed [`PreparedTagProbe`], skipping per-word hash mixing
    /// and allocation checks.
    #[must_use = "Inspect the SlotVerdict to decide whether the word matched."]
    fn probe_prepared(
        &mut self,
        prepared: PreparedTagProbe,
        subject: TextId,
        compute: impl FnOnce() -> Option<SlotVerdict>,
    ) -> Option<SlotVerdict>;
    /// Looks up or computes the pattern verdict for `(scope, predicate, subject)`, never caching
    /// `None` (`Unknown`) outcomes.
    #[cfg(test)]
    #[must_use = "Inspect the SlotVerdict to decide whether the word matched."]
    fn probe(
        &mut self,
        scope: ScopeTag,
        predicate: Count,
        subject: TextId,
        compute: impl FnOnce() -> Option<SlotVerdict>,
    ) -> Option<SlotVerdict>;
}

/// Resolve a witness requirement against a file.
pub(crate) trait EvaluateNeed {
    /// Evaluates one `ScreenNeed` with per-file memoization and short-circuiting.
    #[must_use = "Inspect NeedMemoAnswer to decide whether a witness root is proved empty."]
    fn eval_need<F>(
        &self,
        program: &WitnessProgram,
        id: NeedId,
        file: &F,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer
    where
        F: ScreenFile;
}
