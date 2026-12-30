//! Profiled structural pattern lowering, expansion, key inference, and static profiling service.

use super::interface::PatternLowererServicePort;
use crate::pattern_lower::types::{BoundClauses, ConditionEnv, LoweredScalar, RuleDefs};
use crate::pattern_plan::types::{MatchClause, MatchPlan, PatternFault, StructuralMatch};
use instrumentation::{Instruments, PointName};
#[cfg(test)]
use rustc_hash::FxHashSet;
#[cfg(test)]
use ryo_relations::description::types::KindBits;
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{MatchRule, WrittenClause, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;

mod conditions;
mod conditions_leaf;
mod conditions_scalar;
mod conditions_series;
mod expand;
mod expand_edges;
mod expand_self;
mod expand_steps;
mod guards;
mod invert;
mod invert_audit;
mod invert_facts;
mod invert_selectivity;
mod keys;
mod keys_cache;
mod keys_descendant;
mod keys_engine;
mod keys_summary;
mod lower;
mod properties;
mod property_tests;
mod resolve;
mod scalar_domain;
mod scans;
mod scans_frame;
mod shape;
mod shape_step;

/// Measured implementation of `PatternLowererServicePort`.
pub(super) struct PatternLowererService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> PatternLowererService<I> {
    /// Bind caller instrumentation into the structural pattern lowerer service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> PatternLowererServicePort for PatternLowererService<I> {
    fn lower_rule(
        &self,
        rule: &MatchRule,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                lower::lower_rule(rule, vocabulary, node_count, capabilities)
            })
    }

    fn bind_clause_set(
        &self,
        defs: RuleDefs<'_>,
        clause: &WrittenClause,
        extra_slots: &[WordText],
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<BoundClauses, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                shape::bind_clause_set(
                    defs,
                    clause,
                    extra_slots,
                    vocabulary,
                    node_count,
                    multi_valued_fields,
                )
                .map(BoundClauses)
            })
    }

    fn check_descendant_scans(
        &self,
        root: &StructuralMatch,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                scans::check_descendant_scans(root, vocabulary, multi_valued_fields)
            })
    }

    fn lower_extract_scalar(
        &self,
        value: &WrittenValue,
        env: &mut ConditionEnv<'_>,
    ) -> Result<LoweredScalar, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                conditions_scalar::lower_extract_scalar(value, env)
            })
    }

    fn resolve_slot(
        &self,
        name: &WordText,
        env: &mut ConditionEnv<'_>,
    ) -> Result<Count, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                Ok(conditions_leaf::assign_slot(env.names, env.aliases, name))
            })
    }

    fn finalize_clause(
        &self,
        clause: MatchClause,
        names: Vec<WordText>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<MatchClause, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                shape::finalize_clause(clause, names, vocabulary, node_count, multi_valued_fields)
            })
    }
}

#[cfg(test)]
pub(super) fn invert_facts_root_kinds_for_test(
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> FxHashSet<KindBits> {
    invert_facts::build_vocab_index(vocabulary, node_count).root_kinds
}
