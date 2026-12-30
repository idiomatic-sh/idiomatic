//! Profiled `PatternLowerServicePort` delegating to the internal `PatternLowererServicePort`.

use super::interface::PatternLowerServicePort;
use super::types::{BoundClauses, ConditionEnv, LoweredScalar, RuleDefs};
use crate::pattern_plan::concepts::pattern_lowerer::interface::PatternLowererServicePort;
use crate::pattern_plan::types::{MatchClause, MatchPlan, PatternFault, StructuralMatch};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{MatchRule, WrittenClause, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;

/// Profiled facade implementing `PatternLowerServicePort`.
pub(super) struct PatternLowerService<L, I> {
    /// Internal structural pattern lowerer port.
    lowerer: L,
    /// Measurement kit recording top-level lowering calls.
    instruments: I,
}

impl<L, I> PatternLowerService<L, I>
where
    L: PatternLowererServicePort,
    I: Instruments,
{
    /// Bind the injected internal lowerer and instrumentation kit.
    pub(super) const fn new(lowerer: L, instruments: I) -> Self {
        Self {
            lowerer,
            instruments,
        }
    }
}

impl<L, I> PatternLowerServicePort for PatternLowerService<L, I>
where
    L: PatternLowererServicePort,
    I: Instruments,
{
    fn lower_rule(
        &self,
        rule: &MatchRule,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lowerer
                    .lower_rule(rule, vocabulary, node_count, capabilities)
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
                self.lowerer.bind_clause_set(
                    defs,
                    clause,
                    extra_slots,
                    vocabulary,
                    node_count,
                    multi_valued_fields,
                )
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
                self.lowerer
                    .check_descendant_scans(root, vocabulary, multi_valued_fields)
            })
    }

    fn lower_extract_scalar(
        &self,
        value: &WrittenValue,
        env: &mut ConditionEnv<'_>,
    ) -> Result<LoweredScalar, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lowerer.lower_extract_scalar(value, env)
            })
    }

    fn resolve_slot(
        &self,
        name: &WordText,
        env: &mut ConditionEnv<'_>,
    ) -> Result<Count, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lowerer.resolve_slot(name, env)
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
                self.lowerer.finalize_clause(
                    clause,
                    names,
                    vocabulary,
                    node_count,
                    multi_valued_fields,
                )
            })
    }
}
