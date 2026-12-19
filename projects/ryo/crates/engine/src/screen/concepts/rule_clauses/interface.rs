//! Literal prerequisites and cached requirements for a rule.
use crate::screen::concepts::clauses::types::{CachedRequirementLookup, RawClause};
use crate::screen::concepts::compile::types::ClauseCollectionInput;
use crate::screen::concepts::exact::types::CollectedClauses;
use crate::screen::concepts::exact::types::Proof;
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::load::types::Programs;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

/// Rule-level clause collection and bound requirement derivation.
pub trait RuleClausesServicePort: WordClausesServicePort {
    /// Bind the target language's identifier classifier before deriving cached rule requirements.
    type Clauses<'a, W>: From<(&'a Self, &'a W)> + RuleClauseDeriveServicePort
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive shape and word clauses.
    fn collect_rule_clauses(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        memo: &mut FxHashMap<PlanNodeId, CollectedClauses>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> CollectedClauses;
}

/// Derives and caches per-rule file requirements using a bound identifier classifier.
pub trait RuleClauseDeriveServicePort {
    /// Looks up or computes file requirements for `rule` under `target` using write-once slots.
    fn cached_rule_requirements(
        &self,
        cache: &ScreenRequirements,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> CachedRequirementLookup;
}

/// Derive word clauses from literals in the program dictionary.
pub trait WordClausesServicePort {
    /// Builds one word clause from `GlobAny` `literals` using `spelling`, allowing prefix `*`/`?`
    /// wildcards ahead of the final separator for `Spelling::LastSegment` when the last segment is exact.
    fn plain_spelled_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[TextId],
        spelling: Spelling,
    ) -> Proof<RawClause>;
    /// Builds one word clause from `EndsWith` `literals` for a `Spelling::LastSegment(sep)` column
    /// when every suffix literal contains `sep` followed by a non-empty last segment.
    fn ends_with_last_segment_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[TextId],
        sep: SegmentSeparator,
    ) -> Proof<RawClause>;
}
