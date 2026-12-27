//! Service port for parameterized planning, Stage-1 extraction, Stage-2 comparison plans, and query validation.

use super::errors::ComparePlanError;
use super::types::{ParameterBindings, QueryPlan, RelationSchema, ValidatedQuery};
use crate::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_ryoql::pattern::types::ParamDefinition;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::Count;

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

    /// Parse, substitute static `bindings`, and lower a full RyoQL query with default capabilities.
    ///
    /// # Errors
    /// Refuses syntax errors, missing/mismatched parameters, invalid kinds/fields/columns, or schema mismatches.
    fn plan_query(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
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

    /// Parse, substitute static `bindings`, and lower a parameterized Stage-1 `match` rule directly into a `MatchPlan`.
    ///
    /// # Errors
    /// Refuses syntax errors, missing/mismatched parameters, missing `match` clauses, or structural faults.
    fn lower_with_params(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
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

    /// Validate any single-file or multi-file RyoQL query against `(vocabulary, hosted_schemas, declared_params)` without opening any source file.
    ///
    /// # Errors
    /// Refuses syntax errors, undeclared/mismatched parameters, unknown kinds/fields/relations/columns, or structural compiler-law violations.
    fn validate_query(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
    ) -> Result<ValidatedQuery, ComparePlanError>;
}
