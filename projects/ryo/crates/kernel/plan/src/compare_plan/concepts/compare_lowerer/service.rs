//! Profiled multi-stage query lowerer implementing `CompareLowererServicePort`.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{
    CompareClause, CompareExpr, ParameterBindings, QueryPlan, RelationSchema, ScalarEquiDir,
    ValidatedQuery,
};
use super::interface::CompareLowererServicePort;
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::types::{MatchClause, MatchPlan};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{ParamDefinition, QueryProgram};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeSet;

mod admit;
mod extract;
mod extract_clause;
mod extract_col;
mod extract_one;
mod join_canon;
mod join_check;
mod join_fold;
mod lower_clause;
mod lower_expr;
mod lower_leaf;
mod lower_plan;
mod lower_pred;
mod program;
mod regex_check;
mod regex_glob;
mod regex_hir;
mod regex_value;
mod substitute;
mod substitute_leaf;
mod substitute_pat;
mod substitute_pred;
mod substitute_val;

/// Measured implementation of `CompareLowererServicePort`.
pub(super) struct CompareLowererService<PL, I> {
    /// Stage-1 structural pattern lowerer.
    pattern_lowerer: PL,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<PL, I> CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    /// Bind the Stage-1 pattern lowerer and caller instrumentation into the service.
    pub(super) const fn new(pattern_lowerer: PL, instruments: I) -> Self {
        Self {
            pattern_lowerer,
            instruments,
        }
    }
}

impl<PL, I> CompareLowererServicePort for CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    fn plan_program(
        &self,
        program: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.plan_program_impl(
                    program,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    bindings,
                    capabilities,
                )
            })
    }

    fn lower_match_only(
        &self,
        program: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lower_match_only_impl(program, vocabulary, node_count, bindings, capabilities)
            })
    }

    fn validate_program(
        &self,
        program: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
        capabilities: ProviderCapabilities,
    ) -> Result<ValidatedQuery, ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.validate_program_impl(
                    program,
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
                let joined_set: BTreeSet<Count> = joined.iter().copied().collect();
                join_canon::classify_scalar_equi_pair(left, right, &joined_set, next_binding)
            })
    }

    fn glob_to_regex_source(&self, glob: &WordText) -> WordText {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                regex_glob::glob_to_regex_word(glob)
            })
    }

    fn admit_match_clause(
        &self,
        clause: &MatchClause,
        capabilities: ProviderCapabilities,
    ) -> Result<(), ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                regex_check::validate_match_clause_regexes(clause)?;
                drop(admit::admit_match_clause(clause, capabilities)?);
                Ok(())
            })
    }

    fn admit_compare_clause(&self, clause: &CompareClause) -> Result<(), ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                regex_check::validate_compare_clause_regexes(clause)?;
                join_check::validate_compare_joins(clause)
            })
    }
}
