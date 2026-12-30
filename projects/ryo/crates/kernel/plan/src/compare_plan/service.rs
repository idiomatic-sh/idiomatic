//! Profiled multi-stage query planner implementing `ComparePlanServicePort`.

use super::concepts::compare_lowerer::interface::CompareLowererServicePort;
use super::errors::ComparePlanError;
use super::interface::ComparePlanServicePort;
use super::types::{
    CompareExpr, ExtractPlan, ParameterBindings, QueryPlan, RelationSchema, ScalarEquiDir,
    ValidatedQuery,
};
use crate::pattern_plan::types::MatchPlan;
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::ParamDefinition;
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use std::collections::BTreeMap;

impl ExtractPlan {
    /// Create an empty extraction plan with no clauses or schemas.
    #[must_use = "empty extraction plan is intended as a starting value"]
    pub const fn empty() -> Self {
        Self {
            clauses: Vec::new(),
            schemas: Vec::new(),
        }
    }
}

impl ParameterBindings {
    /// Create an empty set of parameter bindings.
    #[must_use = "empty parameter bindings are intended to be populated or passed to planning"]
    pub const fn empty() -> Self {
        Self(BTreeMap::new())
    }
}

/// Profiled planner lowering parameterized Stage-1 and Stage-2 RyoQL queries.
pub(super) struct ComparePlanService<P, L, I> {
    /// Front-end RyoQL parser.
    parser: P,
    /// Multi-stage program lowerer.
    compare_lower: L,
    /// Measurement kit recording planning phases.
    instruments: I,
}

impl<P, L, I> ComparePlanService<P, L, I>
where
    P: PatternServicePort,
    L: CompareLowererServicePort,
    I: Instruments,
{
    /// Bind the selected parser, compare lowerer, and instrumentation recorder.
    pub(super) const fn new(parser: P, compare_lower: L, instruments: I) -> Self {
        Self {
            parser,
            compare_lower,
            instruments,
        }
    }
}

impl<P, L, I> ComparePlanServicePort for ComparePlanService<P, L, I>
where
    P: PatternServicePort,
    L: CompareLowererServicePort,
    I: Instruments,
{
    fn plan_query_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let parsed = self.parser.parse_program(source)?;
                self.compare_lower.plan_program(
                    parsed,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    bindings,
                    capabilities,
                )
            })
    }

    fn lower_with_params_and_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let parsed = self.parser.parse_program(source)?;
                self.compare_lower.lower_match_only(
                    parsed,
                    vocabulary,
                    node_count,
                    bindings,
                    capabilities,
                )
            })
    }

    fn validate_query_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
        capabilities: ProviderCapabilities,
    ) -> Result<ValidatedQuery, ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let parsed = self.parser.parse_program(source)?;
                self.compare_lower.validate_program(
                    parsed,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    declared_params,
                    capabilities,
                )
            })
    }

    fn classify_scalar_equi_pair(
        &self,
        left: &CompareExpr,
        right: &CompareExpr,
        joined: &[Count],
        next_binding: Count,
    ) -> ScalarEquiDir {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.compare_lower
                    .classify_scalar_equi_pair(left, right, joined, next_binding)
            })
    }

    fn glob_to_regex_source(&self, glob: &WordText) -> WordText {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.compare_lower.glob_to_regex_source(glob)
            })
    }
}
