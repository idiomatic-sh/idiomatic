//! Top-level service port for structural pattern lowering, clause binding, and static profiling.

use super::types::{BoundClause, ConditionEnv, LoweredScalar, RuleDefs};
use crate::pattern_plan::types::{MatchPlan, PatternFault, PlanProfile, StructuralMatch};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, ProviderCapabilities};
use ryo_ryoql::pattern::types::{MatchRule, WrittenClause, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

/// Stateless structural pattern lowerer exposed at the crate boundary.
pub trait PatternLowerServicePort: Send + Sync {
    /// Lower a parsed `MatchRule` against `(vocabulary, node_count, capabilities)` into a `MatchPlan`.
    ///
    /// # Errors
    /// Refuses unknown words, unsupported capabilities, Cartesian scans, and invalid captures.
    fn lower_rule(
        &self,
        rule: &MatchRule,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault>;

    /// Compute the static RyoQL construct cost profile (`EXPLAIN`) for a lowered `MatchPlan`.
    fn explain_plan(&self, plan: &MatchPlan) -> PlanProfile;

    /// Expand and bind one `WrittenClause` with optional extra slots into lowered `BoundClause`s.
    ///
    /// # Errors
    /// Refuses invalid patterns, unknown kinds/fields, or malformed conditions.
    fn bind_clause_set(
        &self,
        defs: RuleDefs<'_>,
        clause: &WrittenClause,
        extra_slots: &[WordText],
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<Vec<BoundClause>, PatternFault>;

    /// Validate that every descendant scan in `root` is properly bounded and Cartesian-safe.
    ///
    /// # Errors
    /// Refuses unbounded or Cartesian descendant scans.
    fn check_descendant_scans(
        &self,
        root: &StructuralMatch,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault>;

    /// Lower one Stage-1 extract scalar expression and classify its compile-time `ScalarDomain`.
    ///
    /// # Errors
    /// Refuses unknown bindings, unsupported properties, or ill-typed scalar operations.
    fn lower_extract_scalar(
        &self,
        value: &WrittenValue,
        env: &mut ConditionEnv<'_>,
    ) -> Result<LoweredScalar, PatternFault>;

    /// Resolve or allocate the dense capture slot index for `name` inside `env`.
    ///
    /// # Errors
    /// Refuses invalid or unresolved binding names.
    fn resolve_slot(
        &self,
        name: &WordText,
        env: &mut ConditionEnv<'_>,
    ) -> Result<Count, PatternFault>;
}
