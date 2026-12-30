//! Service port for parameterized planning, Stage-1 extraction, Stage-2 comparison plans, and query validation.

use super::errors::ComparePlanError;
use super::types::{
    CompareExpr, ParameterBindings, QueryPlan, RelationSchema, ScalarEquiDir, ValidatedQuery,
};
use crate::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::ParamDefinition;
use ryo_ryoql::query_tokens::types::{QueryView, WordText};

/// Compile and validate single-file, parameterized, and multi-stage RyoQL queries without opening source files.
pub trait ComparePlanServicePort: Send + Sync {
    /// Parse, substitute static `bindings`, and lower a full RyoQL query into Stage-1 + Stage-2 plans
    /// validated against `capabilities`.
    ///
    /// # Errors
    /// Refuses syntax errors, missing/mismatched parameters, invalid kinds/fields/columns,
    /// unsupported provider properties, unindexable flat clauses, or schema mismatches.
    fn plan_query_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError>;

    /// Parse, substitute static `bindings`, and lower a parameterized Stage-1 `match` rule directly into a `MatchPlan`
    /// validated against `capabilities`.
    ///
    /// # Errors
    /// Refuses syntax errors, missing/mismatched parameters, missing `match` clauses, unsupported capabilities, or structural faults.
    fn lower_with_params_and_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError>;

    /// Validate any single-file or multi-file RyoQL query against `(vocabulary, hosted_schemas, declared_params, capabilities)`
    /// enforcing the exact compile-time capability and physical dispatch admissibility laws without opening any source file.
    ///
    /// # Errors
    /// Refuses syntax errors, undeclared/mismatched parameters, unknown kinds/fields/relations/columns,
    /// unsupported provider properties, unindexable flat clauses, or structural compiler-law violations.
    fn validate_query_with_capabilities(
        &self,
        source: QueryView<'_>,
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
}
