//! Literal prerequisites and cached requirements for a rule.
use crate::screen::concepts::clauses::types::{CachedRequirementLookup, RawClause};
use crate::screen::concepts::compile::types::ClauseCollectionInput;
use crate::screen::concepts::exact::types::CollectedClauses;
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Spelling;
use ryo_operators::{PlanNodeId, RuleOrdinal};
use ryo_programs::Programs;
use ryo_symbols::lookup::types::FrozenDictionary;
/// Rule-level clause collection and caching.
pub(crate) trait RuleClausesServicePort: WordClausesServicePort {
    /// Looks up or computes file requirements for `rule` under `target` using a per-program lock.
    fn cached_rule_requirements(
        &self,
        cache: &ScreenRequirements,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> CachedRequirementLookup;
    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive shape and word clauses.
    fn collect_rule_clauses(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        memo: &mut FxHashMap<PlanNodeId, CollectedClauses>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> CollectedClauses;
}

/// Derive word clauses from literals in the program dictionary.
pub(crate) trait WordClausesServicePort {
    /// Builds one word clause from `GlobAny` `literals` using `spelling`, allowing prefix `*`/`?`
    /// wildcards ahead of the final separator for `Spelling::LastSegment` when the last segment is exact.
    fn plain_spelled_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[ryo_symbols::lookup::types::TextId],
        spelling: Spelling,
    ) -> Option<RawClause>;
    /// Builds one word clause from `EndsWith` `literals` for a `Spelling::LastSegment(sep)` column
    /// when every suffix literal contains `sep` followed by a non-empty last segment.
    fn ends_with_last_segment_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[ryo_symbols::lookup::types::TextId],
        sep: ryo_language::SegmentSeparator,
    ) -> Option<RawClause>;
}
