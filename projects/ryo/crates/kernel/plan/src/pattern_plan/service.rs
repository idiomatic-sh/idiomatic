//! Bind structural patterns to a single provider's closed vocabulary.

use super::interface::PatternPlanServicePort;
use super::types::{MatchPlan, PatternFault, PlanProfile};
use crate::pattern_lower::interface::PatternLowerServicePort;
use instrumentation::Instruments;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::Count;

/// Structural compiler with a selected lexical front end and pattern lowerer.
pub(super) struct PatternPlanService<P, L, I> {
    /// Parses definitions and scoped expressions.
    parser: P,
    /// Lowers parsed rules and computes static EXPLAIN profiles.
    pattern_lower: L,
    /// Measures planning once per rule.
    instruments: I,
}

impl<P, L, I> PatternPlanService<P, L, I>
where
    P: PatternServicePort,
    L: PatternLowerServicePort,
    I: Instruments,
{
    /// Bind the selected parser, pattern lowerer, and instrumentation.
    pub(super) const fn new(parser: P, pattern_lower: L, instruments: I) -> Self {
        Self {
            parser,
            pattern_lower,
            instruments,
        }
    }
}

impl PlanProfile {
    /// Create a zeroed static plan profile.
    #[must_use = "discarding the constructed PlanProfile loses the zeroed profile"]
    pub const fn empty() -> Self {
        Self {
            clauses: Count::ZERO,
            token_root_clauses: Count::ZERO,
            descendant_edges: Count::ZERO,
            ancestor_edges: Count::ZERO,
            unkeyed_sibling_edges: Count::ZERO,
            keyed_sibling_edges: Count::ZERO,
            token_edges: Count::ZERO,
            semantic_conditions: Count::ZERO,
            flow_conditions: Count::ZERO,
            window_conditions: Count::ZERO,
            or_groups: Count::ZERO,
            regex_predicates: Count::ZERO,
        }
    }
}

impl<P, L, I> PatternPlanServicePort for PatternPlanService<P, L, I>
where
    P: PatternServicePort,
    L: PatternLowerServicePort,
    I: Instruments,
{
    fn lower_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault> {
        self.instruments.measure(module_path!().into(), || {
            let rule = self.parser.parse(source).map_err(PatternFault::Syntax)?;
            self.pattern_lower
                .lower_rule(&rule, vocabulary, node_count, capabilities)
        })
    }

    fn explain(&self, plan: &MatchPlan) -> PlanProfile {
        self.instruments.measure(module_path!().into(), || {
            self.pattern_lower.explain_plan(plan)
        })
    }
}
