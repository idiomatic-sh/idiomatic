//! Prepare and reuse a predicate probe across subjects.

use crate::screen::concepts::compile::types::ScopeTag;
use crate::screen::concepts::witness_run::types::{PreparedTagProbe, SlotVerdict};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;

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
