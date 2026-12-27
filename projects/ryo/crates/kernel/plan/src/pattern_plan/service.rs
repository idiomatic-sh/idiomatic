//! Bind structural patterns to a single provider's closed vocabulary.
mod bind;
pub(super) mod keys;
mod resolve;
mod shape;

use self::bind::{expand_and_bind_clause, validate_const};
use super::concepts::expand::schema::MAX_EXPANDED_BRANCHES;
use super::interface::PatternPlanServicePort;
use super::schema::DescendantScans;
use super::types::{MatchClause, MatchPlan, PatternFault, PlanProfile};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, ProviderCapabilities};
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    ConstDefinition, MatchRule, PatternDefinition, StepDefinition, WrittenClause,
};
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Structural compiler with a selected lexical front end.
pub(super) struct PatternPlanService<P, I> {
    /// Parses definitions and scoped expressions.
    parser: P,
    /// Measures planning once per rule.
    instruments: I,
}
impl<P, I> PatternPlanService<P, I>
where
    I: Instruments,
{
    /// Bind the selected parser dependencies and instrumentation.
    pub(super) const fn new(parser: P, instruments: I) -> Self {
        Self {
            parser,
            instruments,
        }
    }
}

/// Borrowed shared `pattern`, `step`, and `const` declarations for rule and clause lowering.
#[derive(Clone, Copy)]
pub(crate) struct RuleDefs<'a> {
    /// Declared `@pattern` macros.
    pub(crate) patterns: &'a [PatternDefinition],
    /// Declared `through` wrapper steps.
    pub(crate) steps: &'a [StepDefinition],
    /// Declared `const` word and tuple sets.
    pub(crate) consts: &'a [ConstDefinition],
}

/// Bound structural clause together with its dense capture slot table and self-alias map.
pub(crate) type BoundClauseSlots = (MatchClause, Vec<WordText>, BTreeMap<WordText, WordText>);

impl<P, I> PatternPlanServicePort for PatternPlanService<P, I>
where
    P: PatternServicePort,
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
            lower_parsed_rule_with_capabilities(&rule, vocabulary, node_count, capabilities)
        })
    }

    fn explain(&self, plan: &MatchPlan) -> PlanProfile {
        self.instruments
            .measure(module_path!().into(), || PlanProfile::from(plan))
    }
}

/// Lower an already-parsed `MatchRule` into a vocabulary-bound `MatchPlan` validated against `capabilities`.
pub(crate) fn lower_parsed_rule_with_capabilities(
    rule: &MatchRule,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, PatternFault> {
    let defs = RuleDefs {
        patterns: rule.patterns.as_slice(),
        steps: rule.steps.as_slice(),
        consts: rule.consts.as_slice(),
    };
    lower_clauses_with_capabilities(
        defs,
        &rule.first,
        rule.alternatives.as_slice(),
        vocabulary,
        node_count,
        capabilities,
    )
}

/// Lower borrowed rule declarations and clauses into a vocabulary-bound `MatchPlan`.
pub(crate) fn lower_clauses_with_capabilities(
    defs: RuleDefs<'_>,
    first: &WrittenClause,
    alternatives: &[WrittenClause],
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, PatternFault> {
    let mut declarations = FxHashSet::default();
    let mut duplicate = ControlFlow::Continue(());
    for name in defs
        .patterns
        .iter()
        .map(|def| &def.name)
        .chain(defs.steps.iter().map(|def| &def.name))
        .chain(defs.consts.iter().map(|def| &def.name))
    {
        if !declarations.insert(name) {
            duplicate = ControlFlow::Break(name);
            break;
        }
    }
    if let ControlFlow::Break(name) = duplicate {
        return Err(PatternFault::Duplicate(name.clone()));
    }
    for constant in defs.consts {
        validate_const(constant)?;
    }
    let mut clauses = Vec::with_capacity(1 + alternatives.len());
    for written in std::iter::once(first).chain(alternatives) {
        let bound = expand_and_bind_clause(
            defs,
            written,
            &[],
            vocabulary,
            node_count,
            capabilities.multi_valued_fields,
        )?;
        if clauses.len() + bound.len() > MAX_EXPANDED_BRANCHES {
            return Err(PatternFault::Range);
        }
        clauses.extend(bound.into_iter().map(|(item, _, _)| item));
    }
    let mut iter = clauses.into_iter();
    let first_clause = iter.next().ok_or(PatternFault::Element)?;
    let plan = MatchPlan {
        first: first_clause,
        alternatives: iter.collect(),
    };
    for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
        let DescendantScans { .. } =
            DescendantScans::try_from((clause, vocabulary, capabilities.multi_valued_fields))?;
    }
    Ok(plan)
}

/// Expand disjunctive patterns/`contains_self` with explicit field-multiplicity metadata,
/// allocating optional extra slots before resolving.
pub(crate) fn bind_clause_with_slots(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<Vec<BoundClauseSlots>, PatternFault> {
    expand_and_bind_clause(
        defs,
        clause,
        extra_slots,
        vocabulary,
        node_count,
        multi_valued_fields,
    )
}
