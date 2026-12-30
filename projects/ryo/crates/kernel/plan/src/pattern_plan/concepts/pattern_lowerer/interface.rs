//! Structural pattern lowering, expansion, key inference, and static profiling contract.

use crate::pattern_lower::types::{BoundClauses, ConditionEnv, LoweredScalar, RuleDefs};
use crate::pattern_plan::types::{MatchClause, MatchPlan, PatternFault, StructuralMatch};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{MatchRule, WrittenClause, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;

/// Stateless compiler contract lowering parsed RyoQL structural rules and clauses.
pub trait PatternLowererServicePort: Send + Sync {
    /// Lower a parsed structural `MatchRule` into a vocabulary-bound `MatchPlan`.
    ///
    /// # Errors
    ///
    /// Refuses duplicate declarations, unknown words, unsupported properties, Cartesian scans, and invalid captures.
    fn lower_rule(
        &self,
        rule: &MatchRule,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault>;

    /// Expand and lower one `WrittenClause` with optional extra extraction capture slots.
    ///
    /// # Errors
    ///
    /// Refuses unknown definitions, unsupported properties, invalid captures, or expansion overflow.
    fn bind_clause_set(
        &self,
        defs: RuleDefs<'_>,
        clause: &WrittenClause,
        extra_slots: &[WordText],
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<BoundClauses, PatternFault>;

    /// Validate descendant and sibling scan bounds over a lowered `StructuralMatch`.
    ///
    /// # Errors
    ///
    /// Refuses Cartesian products, nested range siblings, and unbounded ancestor scans.
    fn check_descendant_scans(
        &self,
        root: &StructuralMatch,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault>;

    /// Lower one written extraction scalar expression and classify its compile-time `ScalarDomain`.
    ///
    /// # Errors
    ///
    /// Refuses unknown constants, invalid properties, or type-incompatible scalar operations.
    fn lower_extract_scalar(
        &self,
        value: &WrittenValue,
        env: &mut ConditionEnv<'_>,
    ) -> Result<LoweredScalar, PatternFault>;

    /// Resolve or allocate the dense capture slot index for `name` within `env`.
    ///
    /// # Errors
    ///
    /// Returns `PatternFault` if slot resolution fails.
    fn resolve_slot(
        &self,
        name: &WordText,
        env: &mut ConditionEnv<'_>,
    ) -> Result<Count, PatternFault>;

    /// Optimize (`specialize_op_tags`, `invert_root`, `infer_keys_with_metrics`) and validate
    /// (`check_clause_guards`, `check_clause_scans`) a pre-bound `MatchClause`.
    ///
    /// # Errors
    ///
    /// Refuses empty node/element roots, invalid regex or `or` guards, and unbounded or Cartesian scans.
    fn finalize_clause(
        &self,
        clause: MatchClause,
        names: Vec<WordText>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<MatchClause, PatternFault>;
}
