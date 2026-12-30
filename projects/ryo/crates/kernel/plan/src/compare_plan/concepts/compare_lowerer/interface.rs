//! Internal service port for multi-stage query substitution, extraction, comparison lowering, and validation.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{
    CompareClause, CompareExpr, ParameterBindings, QueryPlan, RelationSchema, ScalarEquiDir,
    ValidatedQuery,
};
use crate::pattern_plan::types::{MatchClause, MatchPlan};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{ParamDefinition, QueryProgram};
use ryo_ryoql::query_tokens::types::WordText;

/// Stateless lowering contract for parameterized Stage-1/Stage-2 query programs.
pub trait CompareLowererServicePort: Send + Sync {
    /// Substitute static `bindings` and lower a parsed `QueryProgram` into Stage-1 + Stage-2 plans.
    ///
    /// # Errors
    /// Refuses parameter errors, invalid kinds/fields/relations/columns, invalid regex/globs,
    /// unsupported provider properties, unindexable clauses, schema mismatches, or unbounded joins.
    fn plan_program(
        &self,
        program: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError>;

    /// Substitute static `bindings` and lower a Stage-1 `match` program directly into a `MatchPlan`.
    ///
    /// # Errors
    /// Refuses parameter errors, missing `match` clauses, unsupported capabilities, invalid regexes,
    /// or structural faults.
    fn lower_match_only(
        &self,
        program: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError>;

    /// Statically validate a parsed `QueryProgram` against `(vocabulary, hosted_schemas, declared_params, capabilities)`.
    ///
    /// # Errors
    /// Refuses parameter declaration mismatches, schema errors, invalid expressions/regexes,
    /// unsupported capabilities, unindexable clauses, or unbounded joins.
    fn validate_program(
        &self,
        program: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
        capabilities: ProviderCapabilities,
    ) -> Result<ValidatedQuery, ComparePlanError>;

    /// Classify whether two scalar expressions form a non-constant equi-join key between `joined` and `next_binding`.
    fn classify_scalar_equi_pair(
        &self,
        left: &CompareExpr,
        right: &CompareExpr,
        joined: &[Count],
        next_binding: Count,
    ) -> ScalarEquiDir;

    /// Convert a wildcard glob pattern (`*`, `**`, `?`, `{a,b}`) into an anchored regex source.
    fn glob_to_regex_source(&self, glob: &WordText) -> WordText;

    /// Validate regexes, provider capabilities, and physical dispatch admissibility on one `MatchClause`.
    ///
    /// # Errors
    /// Refuses invalid regex/glob patterns, unsupported provider properties, or unindexable clauses.
    fn admit_match_clause(
        &self,
        clause: &MatchClause,
        capabilities: ProviderCapabilities,
    ) -> Result<(), ComparePlanError>;

    /// Validate Stage-2 regex/glob literals and join hypergraph connectivity on one `CompareClause`.
    ///
    /// # Errors
    /// Refuses invalid regex/glob patterns, unbounded non-equi joins, constant-key Cartesian joins, or empty bindings.
    fn admit_compare_clause(&self, clause: &CompareClause) -> Result<(), ComparePlanError>;
}
