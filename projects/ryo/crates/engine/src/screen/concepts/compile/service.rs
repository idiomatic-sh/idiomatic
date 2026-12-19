// ignore: idiomatic.arch/file-length - Cohesive witness compiler combining WitnessProgram operations, algebra simplification, node compilation, and root preparation under one CompileService impl.
//! Step-level witness compiler, inherent `WitnessProgram` operations, and root compilation.
pub(super) mod source_match;

use super::interface::CompileServicePort;
use super::types::CertificateFacts;
use super::types::ClauseCollectionInput;
use super::types::{
    BindingWitnessPlan, CompileInput, CompilePolicies, CompileState, CompileTarget,
    CrossingDomainRoot, DomainId, EdgeColumns, ExactEligibility, ExactProjectionSpec,
    ExactRowState, FactAvailability, FactColumnFilter, FactScalarTest, FactSlot, FlagTarget,
    GateWitness, GuardWitness, InternedNeed, NeedId, NodeWitness, PatternSlot, Polarity, RootIndex,
    ScopeTag, ScreenDomain, ScreenNeed, SyntaxOnlyFlag, TargetOffer, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY};
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::interface::{
    BindingRequirementsServicePort, ExactServicePort, RelationFactsServicePort,
};
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::exact::types::{
    ColumnProvenance, DomainColumnAlignment, ExactField, FactKeyColumn, NodeColumnAnchor, Proof,
    RowDerivation, TreeDepth,
};
use core::fmt::{Debug, Error as FmtError, Formatter, Result as FmtResult};
use ryo_operators::steps::types::StepNumber;
use ryo_plan::partition::types::NodeDemand;

use crate::screen::concepts::roots::types::AdmittedBinding;
use crate::screen::concepts::word_patterns::constants::MAX_VOCAB_PATTERN_MATCHES;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use crate::screen::concepts::word_patterns::types::{
    CompiledPattern, PatternKey, PatternMatch, PatternText, PatternValidity,
};
use crate::screen::constants::{EMPTY_BYTES, FLAG_FALSE_BYTES, FLAG_TRUE_BYTES};
use crate::screen::types::{ScreenPoint, ScreenRequirements, ScreenTarget};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::AxisArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::SourceMatchesArguments;

use regex::bytes::Regex;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::ColumnOrigin;
use ryo_operators::prepare::types::Gate;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RowFailure;
use ryo_operators::prepare::types::SelectCall;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::StepSummary;
use ryo_operators::prepare::types::StepTest;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::partition::types::{CrossingBound, Cut, RuleCut};
use ryo_programs::bind::types::BoundCrossingsView;
use ryo_programs::bind::types::BoundCutView;
use ryo_programs::bind::types::BoundEmitView;
use ryo_programs::bind::types::BoundGateReadsView;
use ryo_programs::bind::types::BoundKey;
use ryo_programs::bind::types::BoundNodeView;
use ryo_programs::bind::types::BoundPlanView;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::{
    Class, Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_relations::description::interface::DescriptionServicePort as Description;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count};
use ryo_tree::tree_read::types::{FieldCode, Presence};
use std::collections::BTreeSet;

/// Stack capacity for inline consumed-test flags in `apply_select_condition`.
const INLINE_CONSUMED_TESTS: usize = 16_usize;

/// Stack capacity for inline asked-first relations in `collect_asked_first`.
const INLINE_ASKED_RELATIONS: usize = 8_usize;

/// Initial slot reservation for compiled witness domains, needs, edges, and syntax-only flags.
const INITIAL_WITNESS_CAPACITY: usize = 16_usize;

impl WitnessProgram {
    /// Constructs an empty witness program containing only canonical `Any` and `Empty` slots.
    #[must_use = "Use the empty WitnessProgram when no rules are admitted."]
    pub fn empty() -> Self {
        Self {
            domains: vec![ScreenDomain::Any, ScreenDomain::Empty],
            needs: vec![ScreenNeed::Any, ScreenNeed::Empty],
            facts: Vec::new(),
            patterns: Vec::new(),
            roots: Vec::new(),
            root_syntax_bounds: Vec::new(),
            exact: Vec::new(),
            edges: vec![None, None],
            syntax_only: vec![SyntaxOnlyFlag::SyntaxOnly, SyntaxOnlyFlag::SyntaxOnly],
            by_binding: FxHashMap::default(),
            scope_tag: ScopeTag(0_u64),
        }
    }

    /// Collects every `FactSlot` referenced by `domain` into `slots` (sorted and deduplicated).
    fn collect_fact_slots(&self, domain: DomainId, slots: &mut Vec<FactSlot>) {
        match self.domains.get(domain.0) {
            Some(
                ScreenDomain::Fact { slot, .. }
                | ScreenDomain::FactMatching { slot, .. }
                | ScreenDomain::FactScalar { slot, .. },
            ) => {
                slots.push(*slot);
                slots.sort_unstable();
                slots.dedup();
                return;
            }
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Field(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::NonEmptyText
                | ScreenDomain::TextMatching { .. },
            )
            | None => return,
            Some(
                ScreenDomain::Both { .. }
                | ScreenDomain::Either { .. }
                | ScreenDomain::Parents(_)
                | ScreenDomain::Children(_)
                | ScreenDomain::Ancestors(_)
                | ScreenDomain::Descendants(_)
                | ScreenDomain::SameSpan(_),
            ) => {}
        }
        let mut seen_domains = FxHashSet::default();
        let mut stack = vec![domain];
        while let Some(current) = stack.pop() {
            if !seen_domains.insert(current) {
                continue;
            }
            match self.domains.get(current.0) {
                Some(
                    ScreenDomain::Fact { slot, .. }
                    | ScreenDomain::FactMatching { slot, .. }
                    | ScreenDomain::FactScalar { slot, .. },
                ) => {
                    slots.push(*slot);
                }
                Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                    stack.extend([*left, *right]);
                }
                Some(
                    ScreenDomain::Parents(inner)
                    | ScreenDomain::Children(inner)
                    | ScreenDomain::Ancestors(inner)
                    | ScreenDomain::Descendants(inner)
                    | ScreenDomain::SameSpan(inner),
                ) => {
                    stack.push(*inner);
                }
                Some(
                    ScreenDomain::Any
                    | ScreenDomain::Empty
                    | ScreenDomain::HasParent
                    | ScreenDomain::Kind(_)
                    | ScreenDomain::Field(_)
                    | ScreenDomain::Text(_)
                    | ScreenDomain::NonEmptyText
                    | ScreenDomain::TextMatching { .. },
                )
                | None => {}
            }
        }
        slots.sort_unstable();
        slots.dedup();
    }

    /// Collects every `FactSlot` referenced by `need` (including nested domains) into `slots`.
    fn collect_need_fact_slots(&self, need: NeedId, slots: &mut Vec<FactSlot>) {
        match self.needs.get(need.0) {
            Some(ScreenNeed::Some(domain)) => {
                self.collect_fact_slots(*domain, slots);
                return;
            }
            Some(
                ScreenNeed::RowExists(slot)
                | ScreenNeed::FactColumnMatches { slot, .. }
                | ScreenNeed::FactColumnScalar { slot, .. },
            ) => {
                slots.push(*slot);
                slots.sort_unstable();
                slots.dedup();
                return;
            }
            Some(
                ScreenNeed::Any
                | ScreenNeed::Empty
                | ScreenNeed::PathMatches { .. }
                | ScreenNeed::SyntaxMatches { .. }
                | ScreenNeed::SourceBytesMatch { .. }
                | ScreenNeed::InvalidPattern(_),
            )
            | None => return,
            Some(
                ScreenNeed::Both { .. } | ScreenNeed::Either { .. } | ScreenNeed::Terms { .. },
            ) => {}
        }
        let mut seen_needs = FxHashSet::default();
        let mut seen_domains = FxHashSet::default();
        let mut need_stack = vec![need];
        let mut domain_stack = Vec::new();
        while let Some(current) = need_stack.pop() {
            if !seen_needs.insert(current) {
                continue;
            }
            match self.needs.get(current.0) {
                Some(ScreenNeed::Some(domain)) => domain_stack.push(*domain),
                Some(
                    ScreenNeed::RowExists(slot)
                    | ScreenNeed::FactColumnMatches { slot, .. }
                    | ScreenNeed::FactColumnScalar { slot, .. },
                ) => slots.push(*slot),
                Some(ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right }) => {
                    need_stack.extend([*left, *right]);
                }
                Some(ScreenNeed::Terms { terms, .. }) => {
                    need_stack.extend(terms.iter().copied());
                }
                Some(
                    ScreenNeed::Any
                    | ScreenNeed::Empty
                    | ScreenNeed::PathMatches { .. }
                    | ScreenNeed::SyntaxMatches { .. }
                    | ScreenNeed::SourceBytesMatch { .. }
                    | ScreenNeed::InvalidPattern(_),
                )
                | None => {}
            }
        }
        while let Some(current) = domain_stack.pop() {
            if !seen_domains.insert(current) {
                continue;
            }
            match self.domains.get(current.0) {
                Some(
                    ScreenDomain::Fact { slot, .. }
                    | ScreenDomain::FactMatching { slot, .. }
                    | ScreenDomain::FactScalar { slot, .. },
                ) => slots.push(*slot),
                Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                    domain_stack.extend([*left, *right]);
                }
                Some(
                    ScreenDomain::Parents(inner)
                    | ScreenDomain::Children(inner)
                    | ScreenDomain::Ancestors(inner)
                    | ScreenDomain::Descendants(inner)
                    | ScreenDomain::SameSpan(inner),
                ) => {
                    domain_stack.push(*inner);
                }
                Some(
                    ScreenDomain::Any
                    | ScreenDomain::Empty
                    | ScreenDomain::HasParent
                    | ScreenDomain::Kind(_)
                    | ScreenDomain::Field(_)
                    | ScreenDomain::Text(_)
                    | ScreenDomain::NonEmptyText
                    | ScreenDomain::TextMatching { .. },
                )
                | None => {}
            }
        }
        slots.sort_unstable();
        slots.dedup();
    }
}

impl CompileState {
    /// Initializes fresh per-compilation state seeded with `scope_tag`.
    #[must_use = "Pass CompileState into CompileService methods to build a WitnessProgram."]
    pub(crate) fn with_scope(scope_tag: ScopeTag) -> Self {
        let mut domains = Vec::with_capacity(INITIAL_WITNESS_CAPACITY);
        domains.push(ScreenDomain::Any);
        domains.push(ScreenDomain::Empty);
        let mut needs = Vec::with_capacity(INITIAL_WITNESS_CAPACITY);
        needs.push(ScreenNeed::Any);
        needs.push(ScreenNeed::Empty);
        let mut edges = Vec::with_capacity(INITIAL_WITNESS_CAPACITY);
        edges.push(None);
        edges.push(None);
        let mut syntax_only = Vec::with_capacity(INITIAL_WITNESS_CAPACITY);
        syntax_only.push(SyntaxOnlyFlag::SyntaxOnly);
        syntax_only.push(SyntaxOnlyFlag::SyntaxOnly);
        let program = WitnessProgram {
            domains,
            needs,
            facts: Vec::new(),
            patterns: Vec::new(),
            roots: Vec::new(),
            root_syntax_bounds: Vec::new(),
            exact: Vec::new(),
            edges,
            syntax_only,
            by_binding: FxHashMap::default(),
            scope_tag,
        };
        Self {
            program,
            fact_by_relation: FxHashMap::default(),
            pattern_by_key: FxHashMap::default(),
            nodes: FxHashMap::default(),
            guard_memo: FxHashMap::default(),
        }
    }
}

/// Reports whether every position admitted by `id` is statically guaranteed to have non-empty text.
fn domain_guarantees_non_empty_text(program: &WitnessProgram, id: DomainId) -> Presence {
    match program.domains.get(id.0) {
        Some(ScreenDomain::NonEmptyText | ScreenDomain::Empty) => Presence::Present,
        Some(ScreenDomain::Text(spelling)) if !spelling.0.is_empty() => Presence::Present,
        Some(ScreenDomain::Both { left, right }) => {
            if domain_guarantees_non_empty_text(program, *left) == Presence::Present
                || domain_guarantees_non_empty_text(program, *right) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Some(ScreenDomain::Either { left, right }) => {
            if domain_guarantees_non_empty_text(program, *left) == Presence::Present
                && domain_guarantees_non_empty_text(program, *right) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Some(
            ScreenDomain::Any
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. }
            | ScreenDomain::Parents(_)
            | ScreenDomain::Children(_)
            | ScreenDomain::Ancestors(_)
            | ScreenDomain::Descendants(_)
            | ScreenDomain::SameSpan(_),
        )
        | None => Presence::Absent,
    }
}

/// Simplifies and interns one node domain instruction inside `program`.
impl From<(&mut WitnessProgram, ScreenDomain)> for DomainId {
    fn from((program, domain): (&mut WitnessProgram, ScreenDomain)) -> Self {
        match domain {
            ScreenDomain::Any => return DOMAIN_ANY,
            ScreenDomain::Empty => return DOMAIN_EMPTY,
            ScreenDomain::Both { left, right } if left == DOMAIN_EMPTY || right == DOMAIN_EMPTY => {
                return DOMAIN_EMPTY;
            }
            ScreenDomain::Both { left, right } if left == DOMAIN_ANY || left == right => {
                return right;
            }
            ScreenDomain::Both { left, right } if right == DOMAIN_ANY => return left,
            ScreenDomain::Both { left, right } => {
                if let (Some(l_dom), Some(r_dom)) =
                    (program.domains.get(left.0), program.domains.get(right.0))
                {
                    match (l_dom, r_dom) {
                        (ScreenDomain::NonEmptyText, ScreenDomain::Text(spelling))
                            if spelling.0.is_empty() =>
                        {
                            return DOMAIN_EMPTY;
                        }
                        (ScreenDomain::Text(spelling), ScreenDomain::NonEmptyText)
                            if spelling.0.is_empty() =>
                        {
                            return DOMAIN_EMPTY;
                        }
                        (ScreenDomain::NonEmptyText, _)
                            if domain_guarantees_non_empty_text(program, right)
                                == Presence::Present =>
                        {
                            return right;
                        }
                        (_, ScreenDomain::NonEmptyText)
                            if domain_guarantees_non_empty_text(program, left)
                                == Presence::Present =>
                        {
                            return left;
                        }
                        _ => {}
                    }
                }
            }
            ScreenDomain::Either { left, right } if left == DOMAIN_ANY || right == DOMAIN_ANY => {
                return DOMAIN_ANY;
            }
            ScreenDomain::Either { left, right } if left == DOMAIN_EMPTY || left == right => {
                return right;
            }
            ScreenDomain::Either { left, right } if right == DOMAIN_EMPTY => return left,
            ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. }
            | ScreenDomain::Either { .. }
            | ScreenDomain::Parents(_)
            | ScreenDomain::Children(_)
            | ScreenDomain::Ancestors(_)
            | ScreenDomain::Descendants(_)
            | ScreenDomain::SameSpan(_) => {}
        }
        let state = program;
        let id = DomainId(state.domains.len());
        state.domains.push(domain);
        id
    }
}

impl From<(&mut WitnessProgram, ScreenNeed)> for InternedNeed {
    fn from((program, need): (&mut WitnessProgram, ScreenNeed)) -> Self {
        match need {
            ScreenNeed::Any => return Self(NEED_ANY),
            ScreenNeed::Empty => return Self(NEED_EMPTY),
            ScreenNeed::Some(domain) if domain == DOMAIN_ANY => return Self(NEED_ANY),
            ScreenNeed::Some(domain) if domain == DOMAIN_EMPTY => return Self(NEED_EMPTY),
            ScreenNeed::Both { left, right } if left == NEED_EMPTY || right == NEED_EMPTY => {
                return Self(NEED_EMPTY);
            }
            ScreenNeed::Both { left, right } if left == NEED_ANY || left == right => {
                return Self(right);
            }
            ScreenNeed::Both { left, right } if right == NEED_ANY => return Self(left),
            ScreenNeed::Either { left, right } if left == NEED_ANY || right == NEED_ANY => {
                return Self(NEED_ANY);
            }
            ScreenNeed::Either { left, right } if left == NEED_EMPTY || left == right => {
                return Self(right);
            }
            ScreenNeed::Either { left, right } if right == NEED_EMPTY => return Self(left),
            ScreenNeed::Some(_)
            | ScreenNeed::Both { .. }
            | ScreenNeed::Either { .. }
            | ScreenNeed::Terms { .. }
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. }
            | ScreenNeed::InvalidPattern(_) => {}
        }
        let state = program;
        let id = NeedId(state.needs.len());
        state.needs.push(need);
        Self(id)
    }
}

/// Combines upstream `(domain, need)` pairs according to `Gate`.
fn combine_gate_witnesses(
    program: &mut WitnessProgram,
    gate: &Gate,
    inputs: &[GateWitness],
) -> GateWitness {
    match gate {
        Gate::Always => GateWitness {
            domain: DOMAIN_ANY,
            need: NEED_ANY,
        },
        Gate::AllOf(required) => {
            let mut acc_need = NEED_ANY;
            let mut acc_dom = DOMAIN_ANY;
            let mut first = true;
            for &input_num in &required.0 {
                if let Some(item) = inputs.get(usize::from(input_num)) {
                    acc_need = InternedNeed::from((
                        &mut *program,
                        ScreenNeed::Both {
                            left: acc_need,
                            right: item.need,
                        },
                    ))
                    .0;
                    if first {
                        acc_dom = item.domain;
                        first = false;
                    } else if acc_dom != item.domain {
                        acc_dom = DOMAIN_ANY;
                    } else {
                        // Equal domains stay narrowed.
                    }
                }
            }
            GateWitness {
                domain: acc_dom,
                need: acc_need,
            }
        }
        Gate::AnyOf(branches) => {
            let mut acc_need = NEED_EMPTY;
            let mut acc_dom = DOMAIN_EMPTY;
            for &input_num in &branches.0 {
                if let Some(item) = inputs.get(usize::from(input_num)) {
                    acc_need = InternedNeed::from((
                        &mut *program,
                        ScreenNeed::Either {
                            left: acc_need,
                            right: item.need,
                        },
                    ))
                    .0;
                    acc_dom = DomainId::from((
                        &mut *program,
                        ScreenDomain::Either {
                            left: acc_dom,
                            right: item.domain,
                        },
                    ));
                }
            }
            GateWitness {
                domain: acc_dom,
                need: acc_need,
            }
        }
    }
}

/// Returns exact literal spellings when `test` is a plain `GlobAny` test (including single
/// non-nested ASCII brace alternations `{a,b,c}`).
#[must_use = "Use the returned PatternText list for direct kind, field, or text literal witnesses."]
fn exact_literal_globs<C>(
    patterns: &C,
    test: &StepTest,
    symbols: &FrozenDictionary,
) -> Option<Vec<PatternText>>
where
    C: WordPatternsServicePort,
{
    if test.function != Function::GlobAny || test.literals.is_empty() {
        return None;
    }
    let mut literals = Vec::with_capacity(test.literals.len());
    for &word in &test.literals {
        if patterns.push_plain_glob_bytes(TextBytes::from(&symbols[word]), &mut literals)
            == Presence::Absent
        {
            return None;
        }
    }
    Some(literals)
}

/// Fact-slot resolution for a tested input column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TestedFactSlot {
    /// Column does not originate from a known catalog fact table.
    None,
    /// Column originates from a catalog fact table whose row identity aligns with `gate.domain`.
    Aligned(FactSlot),
    /// Column originates from a catalog fact table carried through a multi-source join.
    Joined(FactSlot),
}

/// Borrowed metadata describing a tested input column's kind, provenance, and domain alignment.
#[derive(Clone, Copy)]
struct StepColumnMeta {
    /// Declared cell kind of the tested input column.
    col_kind: Option<CellKind>,
    /// Traced provenance of the tested input column.
    provenance: ColumnProvenance,
    /// Alignment between the tested tree column and the input witness's `domain_column`.
    alignment: DomainColumnAlignment,
    /// Resolved fact slot and alignment classification for catalog-originated columns.
    tested_fact_slot: TestedFactSlot,
}

/// Borrowed context for applying one static `StepTest` onto a node's gate witness.
#[derive(Clone, Copy)]
struct StepTestTarget<'a> {
    /// Plan node owning `test`.
    node: PlanNodeId,
    /// Static predicate being attached.
    test: &'a StepTest,
    /// Bound input source referenced by `test.input`.
    source: &'a BoundSource,
    /// Compiled witness for that input source.
    witness: &'a NodeWitness,
}

/// Borrowed fields of a `BoundSource::Tree` passed to [`CompileService::compile_tree_source`].
#[derive(Clone, Copy)]
struct TreeSourceRef<'a> {
    /// Backing catalog relation.
    relation: Relation,
    /// Tree reading form.
    form: TreeForm,
    /// Projected physical column indices.
    columns: &'a [ColumnNumber],
    /// Full bound source for exact-row derivation.
    source: &'a BoundSource,
}

/// Initial domain, primary node column, and optional edge columns derived before `Select` joins.
#[derive(Clone, Copy)]
struct NodeDomainState {
    /// Node domain at the step output.
    domain: DomainId,
    /// Output column carrying `domain`, if any.
    domain_column: Option<ColumnNumber>,
    /// Own-tree `Elements` anchor column surviving when `domain_column` was dropped.
    anchor_column: Option<ColumnNumber>,
    /// Own-tree `(parent, child)` edge column pair, if preserved.
    edge_columns: Option<EdgeColumns>,
}

/// Matched own-tree `syntax-child` edge joined on `edge.parent = node.id`.
#[derive(Clone, Copy)]
struct ParentEdgeJoin {
    /// Input ordinal of the edge table.
    edge_in: InputNumber,
    /// Edge `(parent, child)` columns.
    edges: EdgeColumns,
    /// Current child-node domain of the edge input.
    edge_dom: DomainId,
    /// Input ordinal of the joined node table.
    node_in: InputNumber,
    /// Current node domain of the joined node input.
    node_dom: DomainId,
}

/// Borrowed context for compiling `Axis` domain reachability witnesses.
#[derive(Clone, Copy)]
struct AxisCompileCtx<'a> {
    /// Plan node owning `axis`.
    node: PlanNodeId,
    /// Axis operator arguments.
    axis: &'a AxisArguments,
    /// Compiled witnesses for each input source.
    compiled_inputs: &'a [NodeWitness],
    /// Narrowed input node domains.
    input_domains: &'a [DomainId],
}

/// Borrowed context for compiling `Select` join domains and scalar fact filters.
#[derive(Clone, Copy)]
struct SelectCompileCtx<'a> {
    /// Plan node owning `select`.
    node: PlanNodeId,
    /// Select operator arguments.
    select: &'a SelectArguments,
    /// Bound input sources of `node`.
    sources: &'a [BoundSource],
    /// Compiled witnesses for each input source.
    compiled_inputs: &'a [NodeWitness],
    /// Output column origins of `node`.
    summary_columns: &'a [ColumnOrigin],
    /// Static step tests attached for this node.
    step_tests: &'a [StepTest],
    /// Whether every static step test was exact-valid.
    exact_valid: PatternValidity,
    /// Whether this step's gate requires every input (`Gate::AllOf`).
    all_of: Presence,
}

/// Capture outcome for one `PlanExpression::Compare` conjunct in `Select`.
#[derive(Clone, Copy)]
enum CompareCapture {
    /// Captured exactly into a keyed `FactScalar` node domain.
    ScalarDomain,
    /// Captured as a 2-source node-equality join.
    Join(ExactJoinKind),
    /// Not directly captured by `apply_select_compare`.
    Uncaptured,
}

/// Resolved `(input, column, kind)` for a `Select` expression column reference.
#[derive(Clone, Copy)]
struct ResolvedSelectCol {
    /// Input ordinal in `select.sources`.
    input: InputNumber,
    /// Logical column ordinal in that input.
    column: ColumnNumber,
    /// Cell kind of that column.
    kind: CellKind,
}

/// Extracted numeric comparison against a whole integer constant.
#[derive(Clone, Copy)]
struct NumberComparison<'a> {
    /// Referenced column expression.
    column: &'a ExpressionColumn,
    /// Right-hand whole integer constant.
    value: WholeNumber,
    /// Normalized comparator with column on the left.
    comparator: Comparator,
}

/// Extracted boolean flag comparison against `"true"` or `"false"`.
#[derive(Clone, Copy)]
struct FlagComparison<'a> {
    /// Referenced column expression.
    column: &'a ExpressionColumn,
    /// Required boolean target value.
    target: FlagTarget,
}

/// Secondary input column proven equal to an own-tree edge's child endpoint in a `SameNode` join.
#[derive(Clone, Copy, PartialEq, Eq)]
struct EquatedEndpoint {
    /// Input ordinal of the equated column.
    input: InputNumber,
    /// Column ordinal in that input.
    column: ColumnNumber,
}

/// Parent-side node domain implied by an own-tree `syntax-child` edge join.
#[derive(Clone, Copy)]
struct EdgeParentDomain {
    /// Input ordinal carrying the edge table.
    input: InputNumber,
    /// Parent column ordinal in that input.
    column: ColumnNumber,
    /// Child column ordinal in that input.
    child: ColumnNumber,
    /// Other-input column proven equal to `child` in a `SameNode` join, if any.
    equated_child: Option<EquatedEndpoint>,
    /// Implied node domain of the parent endpoint.
    domain: DomainId,
}

/// Narrowed output node domain and optional output column chosen after a 2-source `Select` join.
#[derive(Clone, Copy)]
struct JoinDomainResult {
    /// Narrowed output node domain.
    domain: DomainId,
    /// Output column carrying that domain, when projected.
    column: Option<ColumnNumber>,
    /// Preserved own-tree `(parent, child)` edge column pair when both survive a `SameNode` join.
    edge_columns: Option<EdgeColumns>,
}

/// Exact-capture classification of one 2-source `Select` node-equality join conjunct.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExactJoinKind {
    /// Both sides equate their primary `domain_column` (`input0[col0] = input1[col1]`).
    SameNode {
        /// Joined column ordinal on input 0.
        col0: ColumnNumber,
        /// Joined column ordinal on input 1.
        col1: ColumnNumber,
    },
    /// Own-tree `syntax-child` edge joined on `edge.parent = node.id`.
    ParentEdge {
        /// Input ordinal of the edge table.
        edge_in: InputNumber,
        /// Input ordinal of the parent node table.
        node_in: InputNumber,
    },
}

/// Summary of `Select` condition analysis, combining join narrowing and exhaustive capture proof.
#[derive(Clone, Copy)]
struct SelectConditionResult {
    /// Narrowed join domain result for 2-source joins, when applicable.
    join_result: Option<JoinDomainResult>,
    /// `Present` iff every conjunct in `select.condition` (and `ProbeMark::Filtered`) was captured
    /// exactly into `input_domains` or the single join equality.
    all_conjuncts_captured: Presence,
    /// Number of node-equality join conjuncts encountered.
    join_count: Count,
    /// Classification of the captured 2-source node-equality join, when `join_count == 1`.
    join_kind: Option<ExactJoinKind>,
}

/// Column reference and exact literal spellings extracted from a plain-literal `Select` conjunct.
struct PlainLiteralColumn<'a> {
    /// Referenced input column expression.
    column: &'a ExpressionColumn,
    /// Exact literal spellings matched on `column`.
    literals: Vec<&'a LiteralText>,
}

/// One flattened `Select` conjunct tagged with whether it originated from `select.condition`.
#[derive(Clone, Copy)]
struct SelectConjunct<'a> {
    /// Conjunct expression.
    expr: &'a PlanExpression,
    /// `Present` when from `select.condition`; `Absent` when from `ProbeMark::Filtered`.
    from_condition: Presence,
}

/// Static fault-safety classification of a deferred RHS sibling subgraph.
enum SubgraphSafety {
    /// At least one reachable node has `summary.fails != RowFailure::Never` (so `ryo-operators`
    /// marks `subgraph_may_fault == MayFault` and `choose_pair_partner` preserves default order).
    HasRowFailure,
    /// Every reachable node is `PerFile`, `RowFailure::Never`, and reads only native `Tree` leaves.
    CleanTreeOnly,
    /// Every reachable node is `PerFile`, `RowFailure::Never`, has no `Other` leaves, and reads
    /// the listed catalog relations.
    CleanWithCatalog(Vec<Relation>),
    /// Contains a `CrossFile` step or `BoundSource::Other` without `RowFailure`; conservatively unsafe.
    UnsafeOther,
}

/// Borrowed context for compiling a split binding's crossing roots.
struct SplitBindingInput<'a> {
    /// Bound programs table.
    bound: &'a BoundPrograms,
    /// Admitted rule/binding pair.
    entry: AdmittedBinding,
    /// Frontier cut descriptor.
    split: &'a Cut,
    /// Filled relations read by this binding.
    filled_reads: Box<[Relation]>,
    /// Whether this binding has declared or hosted late reads.
    has_late_reads: Presence,
}

/// Intersects `base` with `wrap(other)` when `other != DOMAIN_ANY`.
fn intersect_wrapped_domain(
    program: &mut WitnessProgram,
    base: DomainId,
    other: DomainId,
    wrap: fn(DomainId) -> ScreenDomain,
) -> DomainId {
    if other == DOMAIN_ANY {
        return base;
    }
    let wrapped = DomainId::from((&mut *program, wrap(other)));
    DomainId::from((
        &mut *program,
        ScreenDomain::Both {
            left: base,
            right: wrapped,
        },
    ))
}

/// Computes `(narrowed_from, narrowed_related)` for one in-file `Axis` direction.
fn narrow_axis_domains(
    program: &mut WitnessProgram,
    direction: Direction,
    from_dom: DomainId,
    dom_dom: DomainId,
    need: &mut NeedId,
) -> (DomainId, DomainId) {
    match direction {
        Direction::Parent => (
            intersect_wrapped_domain(program, from_dom, dom_dom, ScreenDomain::Children),
            intersect_wrapped_domain(program, dom_dom, from_dom, ScreenDomain::Parents),
        ),
        Direction::Child => (
            intersect_wrapped_domain(program, from_dom, dom_dom, ScreenDomain::Parents),
            intersect_wrapped_domain(program, dom_dom, from_dom, ScreenDomain::Children),
        ),
        Direction::Ancestor | Direction::NearestAncestor => (
            intersect_wrapped_domain(program, from_dom, dom_dom, ScreenDomain::Descendants),
            intersect_wrapped_domain(program, dom_dom, from_dom, ScreenDomain::Ancestors),
        ),
        Direction::Descendant | Direction::Deep => (
            intersect_wrapped_domain(program, from_dom, dom_dom, ScreenDomain::Ancestors),
            intersect_wrapped_domain(program, dom_dom, from_dom, ScreenDomain::Descendants),
        ),
        Direction::PreviousSibling | Direction::NextSibling => {
            if from_dom != DOMAIN_ANY && dom_dom != DOMAIN_ANY {
                let pf = DomainId::from((&mut *program, ScreenDomain::Parents(from_dom)));
                let pd = DomainId::from((&mut *program, ScreenDomain::Parents(dom_dom)));
                let shared = DomainId::from((
                    &mut *program,
                    ScreenDomain::Both {
                        left: pf,
                        right: pd,
                    },
                ));
                let some_shared = InternedNeed::from((&mut *program, ScreenNeed::Some(shared))).0;
                *need = InternedNeed::from((
                    &mut *program,
                    ScreenNeed::Both {
                        left: *need,
                        right: some_shared,
                    },
                ))
                .0;
            }
            (from_dom, dom_dom)
        }
    }
}

/// Borrowed inputs for non-`Select` operator witness overlays inside `compile_node`.
#[derive(Clone, Copy)]
struct NonSelectOverlayCtx<'a> {
    /// Prepared node being compiled.
    node: PlanNodeId,
    /// Operator call descriptor.
    call: &'a OperatorCall,
    /// Compiled witnesses of `node`'s sources.
    compiled_inputs: &'a [NodeWitness],
    /// Narrowed input node domains.
    input_domains: &'a [DomainId],
}

/// Constructed witness-program and requirement compiler service.
pub(super) struct CompileService<P> {
    /// Retained pattern, exact, description, and instrumentation policies.
    policies: P,
}

impl<P> Debug for CompileService<P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CompileService))
            .finish_non_exhaustive()
    }
}

/// Borrowed requirement-derivation reader pairing a [`CompileService`] owner and classifier.
pub(super) struct CompileRequirementsReader<'a, P, W> {
    /// Borrowed compiler owner.
    owner: &'a P,
    /// Target language identifier classifier.
    classifier: &'a W,
}

impl<'a, P, W> CompileRequirementsReader<'a, P, W> {
    /// Binds compiler owner and language word classifier.
    pub(super) fn with(owner: &'a P, classifier: &'a W) -> Self {
        Self { owner, classifier }
    }
}

impl<'a, P, W> From<(&'a P, &'a W)> for CompileRequirementsReader<'a, P, W> {
    fn from((owner, classifier): (&'a P, &'a W)) -> Self {
        Self::with(owner, classifier)
    }
}

impl<C, A, Desc, I: Instruments> CompileService<CompilePolicies<C, A, Desc, I>>
where
    C: WordPatternsServicePort,
    A: RelationFactsServicePort,
    Desc: Description + Send + Sync,
{
    /// Constructs a witness compiler owning its injected preparation collaborators.
    #[must_use = "Store CompileService inside ScreenService to prepare witness programs and clauses."]
    pub(super) fn new(patterns: C, exact: A, description: Desc, instruments: I) -> Self {
        Self {
            policies: CompilePolicies {
                patterns,
                exact,
                description,
                instruments,
            },
        }
    }
}
impl<C, A, Desc, I: Instruments> CompileService<CompilePolicies<C, A, Desc, I>>
where
    C: WordPatternsServicePort,
    A: ExactServicePort + Send + Sync,
    Desc: Description + Send + Sync,
{
    /// Builds the [`WitnessFact`] descriptor for `relation` using owned catalog and description collaborators.
    fn build_fact_entry(&self, relation: Relation, offer: Option<TargetOffer>) -> WitnessFact {
        let scope = self.policies.exact.scope_of(relation);
        let family = if scope == RowScope::Project {
            WitnessFamily::Project
        } else if self.policies.description.class_of(relation) == Class::Engine {
            WitnessFamily::Row
        } else {
            WitnessFamily::Fact
        };
        let (available, absent) = if family == WitnessFamily::Row {
            (FactAvailability::Available, Presence::Present)
        } else {
            match offer {
                Some(item) => (item.available, item.absent),
                None if family == WitnessFamily::Fact => {
                    (FactAvailability::Unavailable, Presence::Absent)
                }
                None => (FactAvailability::Available, Presence::Present),
            }
        };
        let form = self.policies.exact.fact_form(relation);
        let key_column = match self.policies.exact.key_column_for(relation, form) {
            FactKeyColumn::Indexed(column) => Some(column),
            FactKeyColumn::Unindexed => None,
        };
        let exact = if matches!(
            form,
            FactForm::Filled {
                key: FilledKey::Unique(_),
                ..
            }
        ) && scope == RowScope::File
            && available == FactAvailability::Available
        {
            ExactEligibility::Eligible
        } else {
            ExactEligibility::Ineligible
        };
        WitnessFact {
            relation,
            family,
            key_column,
            available,
            absent,
            exact,
        }
    }

    /// Compiles and deduplicates a pattern in `state.program`.
    fn add_pattern(&self, state: &mut CompileState, key: &PatternKey) -> PatternSlot {
        if let Some(&existing) = state.pattern_by_key.get(key) {
            return existing;
        }
        let compiled = self.policies.patterns.compile(key);
        let prog = &mut state.program;
        let slot = PatternSlot(prog.patterns.len());
        prog.patterns.push(compiled);
        let _old = state.pattern_by_key.insert(key.clone(), slot);
        slot
    }

    /// Ensures a catalog `Relation` has a [`FactSlot`] in `state.program`.
    fn fact_slot(
        &self,
        state: &mut CompileState,
        target: &CompileTarget,
        relation: Relation,
    ) -> FactSlot {
        if let Some(&existing) = state.fact_by_relation.get(&relation) {
            return existing;
        }
        let offer = target.offers.get(&relation).copied();
        let entry = self.build_fact_entry(relation, offer);
        let prog = &mut state.program;
        let slot = FactSlot(prog.facts.len());
        prog.facts.push(entry);
        let _old = state.fact_by_relation.insert(relation, slot);
        slot
    }

    /// Compiles a `BoundSource::Tree` leaf into a [`NodeWitness`].
    fn compile_tree_source(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        tree: TreeSourceRef<'_>,
        _shape: &Shape,
    ) -> NodeWitness {
        let expands = input
            .target
            .offers
            .get(&tree.relation)
            .map_or(Expansions::Included, |item| item.expands);
        let own_tree =
            self.policies.exact.covers_own_tree(tree.relation, expands) == TreeCoverage::OwnTree;
        let in_file_tree = own_tree
            || matches!(
                self.policies.exact.fact_form(tree.relation),
                FactForm::NodeTable(_)
            );
        let (domain, domain_column, edge_columns) =
            match (self.policies.exact.tree_reading(tree.relation), tree.form) {
                (TreeReading::Edges, _) | (_, TreeForm::Edges) => {
                    let has_parent = DomainId::from((&mut state.program, ScreenDomain::HasParent));
                    let parents =
                        DomainId::from((&mut state.program, ScreenDomain::Parents(has_parent)));
                    let _children =
                        DomainId::from((&mut state.program, ScreenDomain::Children(parents)));
                    let parent_col = logical_tree_column(tree.columns, ColumnNumber::from(0_u32));
                    let child_col = logical_tree_column(tree.columns, ColumnNumber::from(1_u32));
                    let edges = if in_file_tree {
                        parent_col
                            .zip(child_col)
                            .map(|(parent, child)| EdgeColumns { parent, child })
                    } else {
                        None
                    };
                    (has_parent, child_col, edges)
                }
                (TreeReading::Nodes | TreeReading::Places, _)
                | (_, TreeForm::Elements | TreeForm::Places) => (
                    DOMAIN_ANY,
                    logical_tree_column(tree.columns, ColumnNumber::from(0_u32)),
                    None,
                ),
                (TreeReading::TokenLinks | TreeReading::Filled, TreeForm::TokenLinks) => {
                    let slot = self.fact_slot(state, input.target, tree.relation);
                    let key_col = state
                        .program
                        .facts
                        .get(slot.0)
                        .and_then(|fact| fact.key_column);
                    (
                        DomainId::from((
                            &mut state.program,
                            ScreenDomain::Fact { slot, filter: None },
                        )),
                        key_col,
                        None,
                    )
                }
            };
        let anchor_column = if in_file_tree && tree.form == TreeForm::Elements {
            domain_column.or(Some(ColumnNumber::from(0_u32)))
        } else {
            None
        };
        let need = InternedNeed::from((&mut state.program, ScreenNeed::Some(domain))).0;
        let exact = if own_tree {
            self.policies
                .exact
                .source_exact_row(tree.source, domain, &state.program)
                .into()
        } else {
            None
        };
        NodeWitness {
            domain,
            domain_column,
            anchor_column,
            edge_columns,
            need,
            exact,
            fact_slot: None,
        }
    }

    /// Compiles one `BoundSource` leaf into a [`NodeWitness`].
    fn compile_source(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        source: &BoundSource,
        shape: &Shape,
    ) -> NodeWitness {
        match source {
            BoundSource::Node(upstream) => self.compile_node(state, input, *upstream),
            BoundSource::Tree {
                relation,
                form,
                columns,
                ..
            } => self.compile_tree_source(
                state,
                input,
                TreeSourceRef {
                    relation: *relation,
                    form: *form,
                    columns,
                    source,
                },
                shape,
            ),
            BoundSource::Catalog { relation, .. } => {
                let slot = self.fact_slot(state, input.target, *relation);
                let fact = state.program.facts.get(slot.0);
                if fact.is_some_and(|item| {
                    item.available == FactAvailability::Unavailable
                        && item.absent == Presence::Absent
                }) {
                    return NodeWitness {
                        domain: DOMAIN_EMPTY,
                        domain_column: None,
                        anchor_column: None,
                        edge_columns: None,
                        need: NEED_EMPTY,
                        exact: None,
                        fact_slot: Some(slot),
                    };
                }
                let key_column = fact.and_then(|item| item.key_column);
                let domain = if key_column.is_some() {
                    DomainId::from((
                        &mut state.program,
                        ScreenDomain::Fact { slot, filter: None },
                    ))
                } else {
                    DOMAIN_ANY
                };
                let need = InternedNeed::from((&mut state.program, ScreenNeed::RowExists(slot))).0;
                let exact = self
                    .policies
                    .exact
                    .source_exact_row(source, domain, &state.program)
                    .into();
                NodeWitness {
                    domain,
                    domain_column: key_column,
                    anchor_column: None,
                    edge_columns: None,
                    need,
                    exact,
                    fact_slot: Some(slot),
                }
            }
            BoundSource::Other => NodeWitness {
                domain: DOMAIN_ANY,
                domain_column: None,
                anchor_column: None,
                edge_columns: None,
                need: NEED_ANY,
                exact: None,
                fact_slot: None,
            },
        }
    }

    /// Applies one static `StepTest` from `StepSummary` onto `(domain, need)`.
    fn apply_step_test(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        step_test: StepTestTarget<'_>,
        gate: &mut GateWitness,
    ) -> PatternValidity {
        let StepTestTarget {
            node,
            test,
            source,
            witness: input_witness,
        } = step_test;
        let col_kind = self
            .policies
            .exact
            .input_column_kind(input.plan, source, test.column)
            .into();
        let provenance = self.policies.exact.trace_column_provenance(
            input.plan,
            node,
            test.input,
            test.column,
            &input.target.offers,
        );
        let alignment = self.policies.exact.domain_column_alignment(
            input.plan,
            node,
            test.input,
            test.column,
            NodeColumnAnchor {
                domain: input_witness.domain_column,
                anchor: input_witness.anchor_column,
            },
            &input.target.offers,
        );
        let summary = PreparedNode::from((input.plan, node)).summary;
        let input_required = match &summary.gate {
            Gate::AllOf(req) => req.0.contains(&test.input),
            Gate::AnyOf(_) | Gate::Always => {
                PreparedNode::from((input.plan, node)).sources.len() == 1_usize
            }
        };
        let tested_fact_slot = match provenance {
            ColumnProvenance::FactColumn { relation, .. } => {
                match state.fact_by_relation.get(&relation).copied() {
                    Some(slot) if input_witness.fact_slot == Some(slot) => {
                        TestedFactSlot::Aligned(slot)
                    }
                    Some(slot) if input_required => TestedFactSlot::Joined(slot),
                    Some(_) | None => TestedFactSlot::None,
                }
            }
            ColumnProvenance::SyntaxKind
            | ColumnProvenance::SourceText
            | ColumnProvenance::ChildField
            | ColumnProvenance::Other => TestedFactSlot::None,
        };
        let meta = StepColumnMeta {
            col_kind,
            provenance,
            alignment,
            tested_fact_slot,
        };
        let symbols = ProgramSymbolsView::from(input.loaded).0;
        if let Some(validity) = apply_exact_literal_test(
            &self.policies.patterns,
            &mut state.program,
            input.target,
            test,
            symbols,
            meta,
            gate,
        ) {
            return validity;
        }
        if matches!(
            meta.provenance,
            ColumnProvenance::SyntaxKind | ColumnProvenance::ChildField
        ) {
            return self.apply_vocab_pattern_test(state, input.target, test, symbols, meta, gate);
        }
        let Some(pattern_key) = self.policies.patterns.build_pattern_key(test, symbols) else {
            return PatternValidity::Refused;
        };
        let can_attach = col_kind == Some(CellKind::File)
            || provenance == ColumnProvenance::SourceText
            || (col_kind == Some(CellKind::Symbol)
                && !matches!(tested_fact_slot, TestedFactSlot::None));
        if !can_attach {
            return PatternValidity::Refused;
        }
        let pat_slot = self.add_pattern(state, &pattern_key);
        Self::attach_compiled_step_pattern(state, pat_slot, meta, gate)
    }

    /// Attaches a compiled `PatternSlot` onto `gate`, recording `InvalidPattern` on refusal.
    fn attach_compiled_step_pattern(
        state: &mut CompileState,
        pat_slot: PatternSlot,
        meta: StepColumnMeta,
        gate: &mut GateWitness,
    ) -> PatternValidity {
        if state
            .program
            .patterns
            .get(pat_slot.0)
            .map_or(PatternValidity::Refused, PatternValidity::from)
            == PatternValidity::Refused
        {
            let InternedNeed(invalid) =
                (&mut state.program, ScreenNeed::InvalidPattern(pat_slot)).into();
            let both = ScreenNeed::Both {
                left: gate.need,
                right: invalid,
            };
            gate.need = InternedNeed::from((&mut state.program, both)).0;
            return PatternValidity::Refused;
        }
        if meta.col_kind == Some(CellKind::File) {
            let path_need = InternedNeed::from((
                &mut state.program,
                ScreenNeed::PathMatches {
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            ))
            .0;
            gate.need = InternedNeed::from((
                &mut state.program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: path_need,
                },
            ))
            .0;
            PatternValidity::Refused
        } else {
            let mut exact_valid = PatternValidity::Valid;
            attach_pattern(&mut state.program, pat_slot, meta, gate, &mut exact_valid);
            exact_valid
        }
    }

    /// Resolves one `ExpressionColumn` inside `select` against `sources`, returning `None` if ambiguous.
    fn resolve_select_col(
        &self,
        plan: &PreparedProgram,
        select: &SelectArguments,
        sources: &[BoundSource],
        col_ref: &ExpressionColumn,
    ) -> Option<ResolvedSelectCol> {
        let mut found: Option<ResolvedSelectCol> = None;
        for (idx, (sel_src, bound_src)) in select.sources.iter().zip(sources.iter()).enumerate() {
            let alias_matches = match (&col_ref.alias, &sel_src.alias) {
                (SourceAlias::Unwritten, _) => true,
                (SourceAlias::Written(_), SourceAlias::Unwritten) => sources.len() == 1_usize,
                (left_alias, right_alias) => left_alias == right_alias,
            };
            if !alias_matches {
                continue;
            }
            if let Proof::Proven(col_info) =
                self.policies
                    .exact
                    .find_source_column(plan, bound_src, &col_ref.column)
            {
                let candidate = ResolvedSelectCol {
                    input: InputNumber::from(idx),
                    column: col_info.column,
                    kind: col_info.kind,
                };
                if found.is_some() {
                    return None;
                }
                found = Some(candidate);
            }
        }
        found
    }

    /// Attaches one scalar (`Number` or `Flag`) fact filter for `resolved` onto `join_state`,
    /// returning `Presence::Present` iff `FactScalar` was intersected into `input_domains`.
    fn attach_fact_scalar(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        resolved: ResolvedSelectCol,
        test: FactScalarTest,
        join_state: &mut JoinPropagateState<'_>,
    ) -> Presence {
        let provenance = self.policies.exact.trace_column_provenance(
            input.plan,
            cx.node,
            resolved.input,
            resolved.column,
            &input.target.offers,
        );
        let ColumnProvenance::FactColumn { relation, column } = provenance else {
            return Presence::Absent;
        };
        let Some(&slot) = state.fact_by_relation.get(&relation) else {
            return Presence::Absent;
        };
        let scalar_need = InternedNeed::from((
            &mut state.program,
            ScreenNeed::FactColumnScalar { slot, column, test },
        ))
        .0;
        *join_state.need = InternedNeed::from((
            &mut state.program,
            ScreenNeed::Both {
                left: *join_state.need,
                right: scalar_need,
            },
        ))
        .0;
        let has_key = state
            .program
            .facts
            .get(slot.0)
            .is_some_and(|fact| fact.key_column.is_some());
        let inp_idx = usize::from(resolved.input);
        if has_key
            && cx
                .compiled_inputs
                .get(inp_idx)
                .is_some_and(|w| w.fact_slot == Some(slot))
            && let Some(dom_slot) = join_state.input_domains.get_mut(inp_idx)
        {
            let scalar_dom = DomainId::from((
                &mut state.program,
                ScreenDomain::FactScalar { slot, column, test },
            ));
            *dom_slot = DomainId::from((
                &mut state.program,
                ScreenDomain::Both {
                    left: *dom_slot,
                    right: scalar_dom,
                },
            ));
            return Presence::Present;
        }
        Presence::Absent
    }

    /// Evaluates a compiled pattern against `target.kinds` or `target.fields`, attaching an exact
    /// `Kind`/`Field` disjunction onto `gate` when a bounded subset matches.
    fn attach_vocab_pattern(
        &self,
        program: &mut WitnessProgram,
        compiled: &CompiledPattern,
        target: &CompileTarget,
        meta: StepColumnMeta,
        gate: &mut GateWitness,
    ) -> PatternValidity {
        match meta.provenance {
            ColumnProvenance::SyntaxKind => {
                let mut matched = Vec::new();
                for (name, &bits) in &target.kinds {
                    match self
                        .policies
                        .patterns
                        .test_pattern(compiled, TextBytes::from(name.0.as_bytes()))
                    {
                        PatternMatch::Matches => matched.push(bits),
                        PatternMatch::Misses => {}
                        PatternMatch::Unknown => return PatternValidity::Refused,
                    }
                }
                if matched.len() == target.kinds.len() {
                    return PatternValidity::Valid;
                }
                if matched.len() > MAX_VOCAB_PATTERN_MATCHES {
                    return PatternValidity::Refused;
                }
                matched.sort_unstable();
                let mut kind_dom = DOMAIN_EMPTY;
                for kind_bits in matched {
                    let one = DomainId::from((&mut *program, ScreenDomain::Kind(kind_bits)));
                    kind_dom = DomainId::from((
                        &mut *program,
                        ScreenDomain::Either {
                            left: kind_dom,
                            right: one,
                        },
                    ));
                }
                attach_aligned_tree_domain(
                    program,
                    kind_dom,
                    meta.alignment,
                    Presence::Absent,
                    gate,
                )
            }
            ColumnProvenance::ChildField => {
                if self
                    .policies
                    .patterns
                    .test_pattern(compiled, TextBytes::from(EMPTY_BYTES))
                    != PatternMatch::Misses
                {
                    return PatternValidity::Refused;
                }
                let mut matched = Vec::new();
                for (name, &code) in &target.fields {
                    if code == FieldCode::from(0_u16) {
                        continue;
                    }
                    match self
                        .policies
                        .patterns
                        .test_pattern(compiled, TextBytes::from(name.0.as_bytes()))
                    {
                        PatternMatch::Matches => matched.push(code),
                        PatternMatch::Misses => {}
                        PatternMatch::Unknown => return PatternValidity::Refused,
                    }
                }
                if matched.len() > MAX_VOCAB_PATTERN_MATCHES {
                    return PatternValidity::Refused;
                }
                matched.sort_unstable();
                let mut field_dom = DOMAIN_EMPTY;
                for field_code in matched {
                    let one = DomainId::from((&mut *program, ScreenDomain::Field(field_code)));
                    field_dom = DomainId::from((
                        &mut *program,
                        ScreenDomain::Either {
                            left: field_dom,
                            right: one,
                        },
                    ));
                }
                attach_aligned_tree_domain(
                    program,
                    field_dom,
                    meta.alignment,
                    Presence::Present,
                    gate,
                )
            }
            ColumnProvenance::SourceText
            | ColumnProvenance::FactColumn { .. }
            | ColumnProvenance::Other => PatternValidity::Refused,
        }
    }

    /// Evaluates a wildcard/regex/prefix/suffix pattern against the closed `target.kinds` or
    /// `target.fields` vocabulary at compile time, preserving `InvalidPattern` faults on refusal.
    fn apply_vocab_pattern_test(
        &self,
        state: &mut CompileState,
        target: &CompileTarget,
        test: &StepTest,
        symbols: &FrozenDictionary,
        meta: StepColumnMeta,
        gate: &mut GateWitness,
    ) -> PatternValidity {
        if !matches!(
            test.function,
            Function::GlobAny | Function::Matches | Function::StartsWith | Function::EndsWith
        ) || (test.function != Function::GlobAny && test.literals.len() != 1_usize)
        {
            return PatternValidity::Refused;
        }
        let Some(pattern_key) = self.policies.patterns.build_pattern_key(test, symbols) else {
            return PatternValidity::Refused;
        };
        let compiled = self.policies.patterns.compile(&pattern_key);
        if PatternValidity::from(&compiled) == PatternValidity::Refused {
            let pat_slot = self.add_pattern(state, &pattern_key);
            let InternedNeed(invalid) =
                (&mut state.program, ScreenNeed::InvalidPattern(pat_slot)).into();
            let both = ScreenNeed::Both {
                left: gate.need,
                right: invalid,
            };
            gate.need = InternedNeed::from((&mut state.program, both)).0;
            return PatternValidity::Refused;
        }
        self.attach_vocab_pattern(&mut state.program, &compiled, target, meta, gate)
    }

    /// Applies one `PlanExpression::Compare` conjunct inside a `Select` condition, reporting
    /// whether it was exhaustively captured into a node domain or 2-source node join equality.
    fn apply_select_compare(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        cmp: &RowComparison,
        join_state: &mut JoinPropagateState<'_>,
    ) -> CompareCapture {
        if let Some(num_cmp) = extract_number_comparison(cmp.comparator, &cmp.left, &cmp.right)
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, num_cmp.column)
            && resolved.kind == CellKind::Number
        {
            if self.attach_fact_scalar(
                state,
                input,
                cx,
                resolved,
                FactScalarTest::Number {
                    comparator: num_cmp.comparator,
                    value: num_cmp.value,
                },
                join_state,
            ) == Presence::Present
            {
                return CompareCapture::ScalarDomain;
            }
        } else if let Some(flag_cmp) =
            extract_flag_comparison(cmp.comparator, &cmp.left, &cmp.right)
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, flag_cmp.column)
            && resolved.kind == CellKind::Flag
        {
            if self.attach_fact_scalar(
                state,
                input,
                cx,
                resolved,
                FactScalarTest::Flag(flag_cmp.target),
                join_state,
            ) == Presence::Present
            {
                return CompareCapture::ScalarDomain;
            }
        } else if cmp.comparator == Comparator::NotEqual
            && let Some(col_ref) = extract_non_empty_text_column(&cmp.left, &cmp.right)
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, col_ref)
            && resolved.kind == CellKind::Symbol
            && self.policies.exact.trace_column_provenance(
                input.plan,
                cx.node,
                resolved.input,
                resolved.column,
                &input.target.offers,
            ) == ColumnProvenance::SourceText
        {
            let inp_idx = usize::from(resolved.input);
            if let Some(input_w) = cx.compiled_inputs.get(inp_idx)
                && self.policies.exact.domain_column_alignment(
                    input.plan,
                    cx.node,
                    resolved.input,
                    resolved.column,
                    NodeColumnAnchor {
                        domain: input_w.domain_column,
                        anchor: input_w.anchor_column,
                    },
                    &input.target.offers,
                ) == DomainColumnAlignment::SameNode
                && let Some(dom_slot) = join_state.input_domains.get_mut(inp_idx)
            {
                let non_empty = DomainId::from((&mut state.program, ScreenDomain::NonEmptyText));
                *dom_slot = DomainId::from((
                    &mut state.program,
                    ScreenDomain::Both {
                        left: *dom_slot,
                        right: non_empty,
                    },
                ));
                return CompareCapture::ScalarDomain;
            }
        } else if cx.all_of == Presence::Present
            && cx.sources.len() == 2_usize
            && cmp.comparator == Comparator::Equal
            && let (PlanExpression::Column(left_col), PlanExpression::Column(right_col)) =
                (cmp.left.as_ref(), cmp.right.as_ref())
            && let (Some(lhs), Some(rhs)) = (
                self.resolve_select_col(input.plan, cx.select, cx.sources, left_col),
                self.resolve_select_col(input.plan, cx.select, cx.sources, right_col),
            )
            && lhs.input != rhs.input
        {
            if lhs.kind == CellKind::Node
                && rhs.kind == CellKind::Node
                && let Some(kind) =
                    propagate_join_equality(&mut state.program, cx, lhs, rhs, join_state)
            {
                return CompareCapture::Join(kind);
            }
            if lhs.kind == CellKind::Span && rhs.kind == CellKind::Span {
                self.propagate_span_join_equality(state, input, cx, lhs, rhs, join_state);
            }
        } else {
            // Other binary comparisons do not narrow scalar or node-join witnesses.
        }
        CompareCapture::Uncaptured
    }

    /// Narrows two own-tree `Elements` inputs joined on `l.span = r.span` via `ScreenDomain::SameSpan`.
    fn propagate_span_join_equality(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        lhs: ResolvedSelectCol,
        rhs: ResolvedSelectCol,
        acc: &mut JoinPropagateState<'_>,
    ) {
        let (lhs_idx, rhs_idx) = (usize::from(lhs.input), usize::from(rhs.input));
        let (Some(w_l), Some(w_r)) = (
            cx.compiled_inputs.get(lhs_idx),
            cx.compiled_inputs.get(rhs_idx),
        ) else {
            return;
        };
        let l_aligned = self.policies.exact.domain_column_alignment(
            input.plan,
            cx.node,
            lhs.input,
            lhs.column,
            NodeColumnAnchor {
                domain: w_l.domain_column,
                anchor: w_l.anchor_column,
            },
            &input.target.offers,
        ) == DomainColumnAlignment::SameNode;
        let r_aligned = self.policies.exact.domain_column_alignment(
            input.plan,
            cx.node,
            rhs.input,
            rhs.column,
            NodeColumnAnchor {
                domain: w_r.domain_column,
                anchor: w_r.anchor_column,
            },
            &input.target.offers,
        ) == DomainColumnAlignment::SameNode;
        if !l_aligned || !r_aligned {
            return;
        }
        let (Some(&dom_l), Some(&dom_r)) = (
            acc.input_domains.get(lhs_idx),
            acc.input_domains.get(rhs_idx),
        ) else {
            return;
        };
        if dom_r != DOMAIN_ANY {
            let same_r = DomainId::from((&mut state.program, ScreenDomain::SameSpan(dom_r)));
            let next_l = DomainId::from((
                &mut state.program,
                ScreenDomain::Both {
                    left: dom_l,
                    right: same_r,
                },
            ));
            if let Some(slot) = acc.input_domains.get_mut(lhs_idx) {
                *slot = next_l;
            }
            if next_l != DOMAIN_ANY {
                let some = InternedNeed::from((&mut state.program, ScreenNeed::Some(next_l))).0;
                *acc.need = InternedNeed::from((
                    &mut state.program,
                    ScreenNeed::Both {
                        left: *acc.need,
                        right: some,
                    },
                ))
                .0;
                acc.join_narrowed = Presence::Present;
            }
        }
        if dom_l != DOMAIN_ANY {
            let same_l = DomainId::from((&mut state.program, ScreenDomain::SameSpan(dom_l)));
            let next_r = DomainId::from((
                &mut state.program,
                ScreenDomain::Both {
                    left: dom_r,
                    right: same_l,
                },
            ));
            if let Some(slot) = acc.input_domains.get_mut(rhs_idx) {
                *slot = next_r;
            }
            if next_r != DOMAIN_ANY {
                let some = InternedNeed::from((&mut state.program, ScreenNeed::Some(next_r))).0;
                *acc.need = InternedNeed::from((
                    &mut state.program,
                    ScreenNeed::Both {
                        left: *acc.need,
                        right: some,
                    },
                ))
                .0;
                acc.join_narrowed = Presence::Present;
            }
        }
    }

    /// Applies one `PlanExpression::In` numeric membership conjunct inside a `Select` condition.
    fn apply_select_in(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        pair: &ExpressionPair,
        join_state: &mut JoinPropagateState<'_>,
    ) {
        let PlanExpression::Column(col_ref) = pair.left.as_ref() else {
            return;
        };
        let Some(numbers) = extract_whole_number_list(pair.right.as_ref()) else {
            return;
        };
        let Some(resolved) = self.resolve_select_col(input.plan, cx.select, cx.sources, col_ref)
        else {
            return;
        };
        if resolved.kind != CellKind::Number {
            return;
        }
        let provenance = self.policies.exact.trace_column_provenance(
            input.plan,
            cx.node,
            resolved.input,
            resolved.column,
            &input.target.offers,
        );
        let ColumnProvenance::FactColumn { relation, column } = provenance else {
            return;
        };
        let Some(&slot) = state.fact_by_relation.get(&relation) else {
            return;
        };
        let mut any_need = NEED_EMPTY;
        for value in numbers {
            let term = InternedNeed::from((
                &mut state.program,
                ScreenNeed::FactColumnScalar {
                    slot,
                    column,
                    test: FactScalarTest::Number {
                        comparator: Comparator::Equal,
                        value,
                    },
                },
            ))
            .0;
            any_need = InternedNeed::from((
                &mut state.program,
                ScreenNeed::Either {
                    left: any_need,
                    right: term,
                },
            ))
            .0;
        }
        *join_state.need = InternedNeed::from((
            &mut state.program,
            ScreenNeed::Both {
                left: *join_state.need,
                right: any_need,
            },
        ))
        .0;
    }

    /// Reports whether `expr` is exhaustively covered by an unconsumed `StepTest` in `cx.step_tests`
    /// with exact literal-value equality.
    fn conjunct_covered_by_step_tests(
        &self,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        conjunct: SelectConjunct<'_>,
        consumed: &mut [Presence],
    ) -> Presence {
        if cx.exact_valid != PatternValidity::Valid || conjunct.from_condition != Presence::Present
        {
            return Presence::Absent;
        }
        let symbols = ProgramSymbolsView::from(input.loaded).0;
        if let Some(matched) = extract_plain_literal_column(conjunct.expr)
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, matched.column)
        {
            if let [only] = matched.literals.as_slice() {
                let expected = only.as_ref().as_bytes();
                for (idx, test) in cx.step_tests.iter().enumerate() {
                    if consumed.get(idx).copied() == Some(Presence::Present)
                        || test.input != resolved.input
                        || test.column != resolved.column
                        || test.function != Function::GlobAny
                    {
                        continue;
                    }
                    if let [word] = test.literals.as_ref()
                        && &symbols[*word] == expected
                    {
                        if let Some(slot) = consumed.get_mut(idx) {
                            *slot = Presence::Present;
                        }
                        return Presence::Present;
                    }
                }
            } else {
                let mut expected: Vec<&[u8]> = matched
                    .literals
                    .iter()
                    .map(|lit| lit.as_ref().as_bytes())
                    .collect();
                expected.sort_unstable();
                for (idx, test) in cx.step_tests.iter().enumerate() {
                    if consumed.get(idx).copied() == Some(Presence::Present)
                        || test.input != resolved.input
                        || test.column != resolved.column
                        || test.function != Function::GlobAny
                        || test.literals.len() != expected.len()
                    {
                        continue;
                    }
                    let mut actual: Vec<&[u8]> =
                        test.literals.iter().map(|&word| &symbols[word]).collect();
                    actual.sort_unstable();
                    if actual == expected {
                        if let Some(slot) = consumed.get_mut(idx) {
                            *slot = Presence::Present;
                        }
                        return Presence::Present;
                    }
                }
            }
        }
        if let PlanExpression::Call(call) = conjunct.expr
            && matches!(
                call.function,
                Function::StartsWith
                    | Function::EndsWith
                    | Function::Matches
                    | Function::NaturalLess
                    | Function::NumericGreaterOrEqual
                    | Function::FloatTextGreaterOrEqual
            )
            && let [
                PlanExpression::Column(col_ref),
                PlanExpression::Literal(PlanConstant::Text(lit)),
            ] = call.arguments.as_slice()
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, col_ref)
        {
            let expected = lit.as_ref().as_bytes();
            for (idx, test) in cx.step_tests.iter().enumerate() {
                if consumed.get(idx).copied() == Some(Presence::Present)
                    || test.input != resolved.input
                    || test.column != resolved.column
                    || test.function != call.function
                {
                    continue;
                }
                if let [word] = test.literals.as_ref()
                    && &symbols[*word] == expected
                {
                    if let Some(slot) = consumed.get_mut(idx) {
                        *slot = Presence::Present;
                    }
                    return Presence::Present;
                }
            }
        }
        Presence::Absent
    }

    /// Applies one flattened conjunct inside a `Select` condition, reporting whether it was
    /// exhaustively captured and any 2-source node join kind it established.
    fn apply_select_conjunct(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        conjunct: SelectConjunct<'_>,
        join_state: &mut JoinPropagateState<'_>,
        consumed_tests: &mut [Presence],
    ) -> CompareCapture {
        let mut step_covered = || {
            if self.conjunct_covered_by_step_tests(input, cx, conjunct, consumed_tests)
                == Presence::Present
            {
                CompareCapture::ScalarDomain
            } else {
                CompareCapture::Uncaptured
            }
        };
        match conjunct.expr {
            PlanExpression::Compare(cmp) => {
                match self.apply_select_compare(state, input, cx, cmp, join_state) {
                    hit @ (CompareCapture::ScalarDomain | CompareCapture::Join(_)) => hit,
                    CompareCapture::Uncaptured => step_covered(),
                }
            }
            PlanExpression::In(pair) => {
                self.apply_select_in(state, input, cx, pair, join_state);
                step_covered()
            }
            PlanExpression::Column(col_ref) => {
                if let Some(resolved) =
                    self.resolve_select_col(input.plan, cx.select, cx.sources, col_ref)
                    && resolved.kind == CellKind::Flag
                    && self.attach_fact_scalar(
                        state,
                        input,
                        cx,
                        resolved,
                        FactScalarTest::Flag(FlagTarget::True),
                        join_state,
                    ) == Presence::Present
                {
                    CompareCapture::ScalarDomain
                } else {
                    CompareCapture::Uncaptured
                }
            }
            PlanExpression::Call(_) | PlanExpression::Or(_) => step_covered(),
            PlanExpression::And(_)
            | PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Not(_)
            | PlanExpression::NotIn(_)
            | PlanExpression::Number(_) => CompareCapture::Uncaptured,
        }
    }

    /// Applies `Select` condition numeric/flag fact filters before 2-source node/edge join domain
    /// propagation so join snapshots observe every scalar-narrowed input domain.
    fn apply_select_condition(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        input_domains: &mut [DomainId],
        need: &mut NeedId,
    ) -> SelectConditionResult {
        let single_cond = match (&cx.select.condition, &cx.select.probe) {
            (RowCondition::Tested(cond), ProbeMark::Unmarked) => {
                let expr = cond.as_ref();
                (!matches!(expr, PlanExpression::And(_))).then_some(SelectConjunct {
                    expr,
                    from_condition: Presence::Present,
                })
            }
            _ => None,
        };
        let mut owned_conjuncts: Vec<SelectConjunct<'_>> = Vec::new();
        let conjuncts: &[SelectConjunct<'_>] = if let Some(single) = single_cond.as_ref() {
            std::slice::from_ref(single)
        } else {
            if let RowCondition::Tested(cond) = &cx.select.condition {
                flatten_tagged_conjuncts(cond.as_ref(), Presence::Present, &mut owned_conjuncts);
            }
            if let ProbeMark::Filtered(extra) = &cx.select.probe {
                flatten_tagged_conjuncts(extra.as_ref(), Presence::Absent, &mut owned_conjuncts);
            }
            &owned_conjuncts
        };
        if conjuncts.is_empty() {
            return SelectConditionResult {
                join_result: None,
                all_conjuncts_captured: Presence::Present,
                join_count: Count::from(0_usize),
                join_kind: None,
            };
        }
        let mut join_state = JoinPropagateState {
            input_domains,
            need,
            edge_parent_dom: None,
            join_narrowed: Presence::Absent,
        };
        let mut inline_consumed = [Presence::Absent; INLINE_CONSUMED_TESTS];
        let mut overflow_consumed = Vec::new();
        let consumed_tests: &mut [Presence] =
            if let Some(slice) = inline_consumed.get_mut(..cx.step_tests.len()) {
                slice
            } else {
                overflow_consumed.resize(cx.step_tests.len(), Presence::Absent);
                &mut overflow_consumed
            };
        let mut all_conjuncts_captured = Presence::Present;
        let mut join_count = 0_usize;
        let mut join_kind = None;

        // Pass 1: scalar/literal/flag/pattern filters; Pass 2: column-to-column join equalities.
        for want_join_pass in [Presence::Absent, Presence::Present] {
            for &conjunct in conjuncts {
                if is_col_eq_col(conjunct.expr) != want_join_pass {
                    continue;
                }
                match self.apply_select_conjunct(
                    state,
                    input,
                    cx,
                    conjunct,
                    &mut join_state,
                    consumed_tests,
                ) {
                    CompareCapture::ScalarDomain => {}
                    CompareCapture::Join(kind) => {
                        join_count = join_count.saturating_add(1_usize);
                        join_kind = Some(kind);
                    }
                    CompareCapture::Uncaptured => all_conjuncts_captured = Presence::Absent,
                }
            }
        }
        let join_result = if join_state.join_narrowed == Presence::Absent {
            None
        } else {
            select_output_join_domain(cx, join_state.input_domains, join_state.edge_parent_dom)
        };
        SelectConditionResult {
            join_result,
            all_conjuncts_captured,
            join_count: Count::from(join_count),
            join_kind,
        }
    }

    /// Applies all static `summary.tests` onto `input_domains` and `gate_need`, running exact-literal
    /// tree tests before pattern tests so `TextMatching` intersects narrowed `Kind`/`Field` domains.
    fn apply_node_step_tests(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
        compiled_inputs: &[NodeWitness],
        input_domains: &mut [DomainId],
        gate_need: &mut NeedId,
    ) -> PatternValidity {
        let sources = PreparedNode::from((input.plan, node)).sources;
        let summary = PreparedNode::from((input.plan, node)).summary;
        let symbols = ProgramSymbolsView::from(input.loaded).0;
        let mut exact_valid = PatternValidity::Valid;
        for pass in [Presence::Present, Presence::Absent] {
            for test in &summary.tests {
                let is_exact_lit =
                    if exact_literal_globs(&self.policies.patterns, test, symbols).is_some() {
                        Presence::Present
                    } else {
                        Presence::Absent
                    };
                if is_exact_lit != pass {
                    continue;
                }
                let inp_idx = usize::from(test.input);
                if let (Some(src), Some(input_w), Some(&cur_dom)) = (
                    sources.get(inp_idx),
                    compiled_inputs.get(inp_idx),
                    input_domains.get(inp_idx),
                ) {
                    let target_test = StepTestTarget {
                        node,
                        test,
                        source: src,
                        witness: input_w,
                    };
                    let mut local_gate = GateWitness {
                        domain: cur_dom,
                        need: *gate_need,
                    };
                    if self.apply_step_test(state, input, target_test, &mut local_gate)
                        == PatternValidity::Refused
                    {
                        exact_valid = PatternValidity::Refused;
                    }
                    if let Some(slot) = input_domains.get_mut(inp_idx) {
                        *slot = local_gate.domain;
                    }
                    *gate_need = local_gate.need;
                    if local_gate.domain != DOMAIN_ANY {
                        let some_dom = InternedNeed::from((
                            &mut state.program,
                            ScreenNeed::Some(local_gate.domain),
                        ))
                        .0;
                        *gate_need = InternedNeed::from((
                            &mut state.program,
                            ScreenNeed::Both {
                                left: *gate_need,
                                right: some_dom,
                            },
                        ))
                        .0;
                    }
                } else {
                    exact_valid = PatternValidity::Refused;
                }
            }
        }
        exact_valid
    }

    /// Propagates exact row provenance across an exhaustively-captured 2-source semijoin `Select`.
    fn propagate_two_source_select_exact(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        input_domains: &[DomainId],
        join_kind: ExactJoinKind,
    ) -> Option<ExactRowState> {
        let e0 = cx.compiled_inputs.first()?.exact.as_ref()?;
        let e1 = cx.compiled_inputs.get(1_usize)?.exact.as_ref()?;
        let combined_guard = InternedNeed::from((
            &mut state.program,
            ScreenNeed::Either {
                left: e0.guard,
                right: e1.guard,
            },
        ))
        .0;
        let extra_facts = merge_fact_slots(&e0.extra_facts, &e1.extra_facts);
        let try_side = |kept_input: InputNumber, facts: Box<[FactSlot]>| -> Option<ExactRowState> {
            let idx = usize::from(kept_input);
            let parent_row = if idx == 0_usize { e0 } else { e1 };
            let out_domain = *input_domains.get(idx)?;
            (out_domain != DOMAIN_ANY)
                .then(|| {
                    self.policies
                        .exact
                        .project_exact_from_input(
                            input.plan,
                            ExactProjectionSpec {
                                node: cx.node,
                                kept_input,
                                parent_row,
                                out_domain,
                                guard: combined_guard,
                                extra_facts: facts,
                                require_node_id: Presence::Present,
                            },
                        )
                        .into()
                })
                .flatten()
        };
        match join_kind {
            ExactJoinKind::SameNode { col0, col1 } => {
                let is_depth0_node = |row: &ExactRowState, col: ColumnNumber| match usize::try_from(
                    u32::from(col),
                ) {
                    Ok(idx) => row.columns.get(idx).is_some_and(|exact_col| {
                        exact_col.depth == TreeDepth(0_u8)
                            && exact_col.field == ExactField::Location(LocationColumn::Node)
                    }),
                    Err(_) => false,
                };
                let out_domain = *input_domains.first()?;
                if out_domain == DOMAIN_ANY
                    || !is_depth0_node(e0, col0)
                    || !is_depth0_node(e1, col1)
                {
                    return None;
                }
                self.policies
                    .exact
                    .project_exact_same_node(
                        input.plan,
                        cx.node,
                        [e0, e1],
                        out_domain,
                        combined_guard,
                        extra_facts,
                    )
                    .into()
            }
            ExactJoinKind::ParentEdge { edge_in, node_in } => {
                // Parent side survives uniquely only when semijoin-probed (`ProbeMark::Probed(edge_in)`).
                if matches!(cx.select.probe, ProbeMark::Probed(probed) if usize::from(probed) == usize::from(edge_in))
                    && let Some(projected) = try_side(node_in, extra_facts.clone())
                {
                    return Some(projected);
                }
                // Child side has at most 1 parent in a tree, so multiplicity <= 1 per child unconditionally.
                try_side(edge_in, extra_facts)
            }
        }
    }

    /// Propagates exact row provenance across an exhaustively-captured 1-source or semijoin 2-source `Select`.
    fn propagate_select_exact(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        input_domains: &[DomainId],
        dom_state: NodeDomainState,
        capture: SelectConditionResult,
    ) -> Option<ExactRowState> {
        let summary = PreparedNode::from((input.plan, cx.node)).summary;
        if cx.exact_valid != PatternValidity::Valid
            || !matches!(summary.fails, RowFailure::Never)
            || cx.select.count != CountMark::Unmarked
            || capture.all_conjuncts_captured != Presence::Present
        {
            return None;
        }
        if cx.sources.len() == 1_usize {
            let parent_exact = cx.compiled_inputs.first()?.exact.as_ref()?;
            if dom_state.domain == DOMAIN_ANY {
                return None;
            }
            let require_node_id = if parent_exact.guard == NEED_EMPTY {
                Presence::Absent
            } else {
                Presence::Present
            };
            return self
                .policies
                .exact
                .project_exact_from_input(
                    input.plan,
                    ExactProjectionSpec {
                        node: cx.node,
                        kept_input: InputNumber::from(0_usize),
                        parent_row: parent_exact,
                        out_domain: dom_state.domain,
                        guard: parent_exact.guard,
                        extra_facts: parent_exact.extra_facts.clone(),
                        require_node_id,
                    },
                )
                .into();
        }
        if cx.sources.len() != 2_usize || usize::from(capture.join_count) != 1_usize {
            return None;
        }
        let join_kind = capture.join_kind?;
        self.propagate_two_source_select_exact(state, input, cx, input_domains, join_kind)
    }

    /// Reports whether `relation` is a per-file language-provider-filled relation (never engine-
    /// or project-scoped), which is safe to probe lazily during `Screen::checks` for RHS guards.
    fn is_provider_filled_relation(&self, relation: Relation) -> Presence {
        if self.policies.exact.scope_of(relation) != RowScope::Project
            && self.policies.description.class_of(relation) != Class::Engine
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Classifies fault-safety of a deferred RHS sibling source without mutating `WitnessProgram`.
    fn classify_subgraph_safety(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
    ) -> SubgraphSafety {
        let mut stack = Vec::new();
        let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
        let mut catalogs: BTreeSet<Relation> = BTreeSet::new();
        let mut has_unsafe_other = false;
        match source {
            BoundSource::Node(id) => stack.push(*id),
            BoundSource::Tree { .. } => return SubgraphSafety::CleanTreeOnly,
            BoundSource::Catalog { relation, .. } => {
                if self.is_provider_filled_relation(*relation) == Presence::Present {
                    return SubgraphSafety::CleanWithCatalog(vec![*relation]);
                }
                return SubgraphSafety::UnsafeOther;
            }
            BoundSource::Other => return SubgraphSafety::UnsafeOther,
        }
        while let Some(cur) = stack.pop() {
            if !visited.insert(cur) {
                continue;
            }
            let summary = PreparedNode::from((plan, cur)).summary;
            if !matches!(summary.fails, RowFailure::Never) {
                return SubgraphSafety::HasRowFailure;
            }
            if PreparedNode::from((plan, cur)).scope != StepScope::PerFile {
                has_unsafe_other = true;
            }
            for src in PreparedNode::from((plan, cur)).sources {
                match src {
                    BoundSource::Node(up) => stack.push(*up),
                    BoundSource::Tree { .. } => {}
                    BoundSource::Catalog { relation, .. } => {
                        if self.is_provider_filled_relation(*relation) == Presence::Present {
                            let _ins = catalogs.insert(*relation);
                        } else {
                            has_unsafe_other = true;
                        }
                    }
                    BoundSource::Other => has_unsafe_other = true,
                }
            }
        }
        if has_unsafe_other {
            SubgraphSafety::UnsafeOther
        } else if catalogs.is_empty() {
            SubgraphSafety::CleanTreeOnly
        } else {
            SubgraphSafety::CleanWithCatalog(catalogs.into_iter().collect())
        }
    }

    /// Compiles a fault-safe emptiness guard for one deferred RHS `BoundSource`, rejecting
    /// `live_left` (which is already known non-empty whenever exact certification is attempted)
    /// and rejecting engine/project catalog relations that cannot be lazily filled during `checks`.
    fn compile_rhs_guard_source(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        source: &BoundSource,
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        match source {
            BoundSource::Node(up) => {
                self.compile_rhs_guard_node(state, input, *up, live_left, hit_live_left)
            }
            BoundSource::Catalog { relation, .. } => {
                if self.is_provider_filled_relation(*relation) != Presence::Present {
                    return None;
                }
                let slot = self.fact_slot(state, input.target, *relation);
                let fact = state.program.facts.get(slot.0);
                let need = if fact.is_some_and(|item| {
                    item.available == FactAvailability::Unavailable
                        && item.absent == Presence::Absent
                }) {
                    NEED_EMPTY
                } else {
                    InternedNeed::from((&mut state.program, ScreenNeed::RowExists(slot))).0
                };
                (need != NEED_ANY).then_some(GuardWitness {
                    need,
                    extra_facts: Box::new([]),
                })
            }
            BoundSource::Tree { .. } | BoundSource::Other => None,
        }
    }

    /// Attaches catalog `FactSlot`s from a clean sibling branch onto `base_guard` when needed.
    fn attach_clean_sibling_guard(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        base_guard: GuardWitness,
        sibling_safety: SubgraphSafety,
        allow_row_failure_short_circuit: Presence,
    ) -> Option<GuardWitness> {
        match sibling_safety {
            SubgraphSafety::HasRowFailure
                if allow_row_failure_short_circuit == Presence::Present =>
            {
                Some(base_guard)
            }
            SubgraphSafety::CleanTreeOnly => Some(base_guard),
            SubgraphSafety::CleanWithCatalog(rels) => {
                let mut slots: Vec<FactSlot> = base_guard.extra_facts.to_vec();
                for rel in rels {
                    slots.push(self.fact_slot(state, input.target, rel));
                }
                slots.sort_unstable();
                slots.dedup();
                Some(GuardWitness {
                    need: base_guard.need,
                    extra_facts: slots.into_boxed_slice(),
                })
            }
            SubgraphSafety::HasRowFailure | SubgraphSafety::UnsafeOther => None,
        }
    }

    /// Compiles a fault-safe emptiness guard for a deferred RHS `PlanNodeId` (memoized in `state.guard_memo`).
    fn compile_rhs_guard_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        if live_left == Some(node) {
            *hit_live_left = Presence::Present;
            return None;
        }
        if let Some(cached) = state.guard_memo.get(&node) {
            return cached.clone();
        }
        let mut local_hit = Presence::Absent;
        let result = self.compute_rhs_guard_node(state, input, node, live_left, &mut local_hit);
        if local_hit == Presence::Present {
            *hit_live_left = Presence::Present;
        } else {
            let _old = state.guard_memo.insert(node, result.clone());
        }
        result
    }

    /// Computes a fault-safe guard for a 2-source `Select` RHS honoring `choose_pair_partner`.
    fn compute_rhs_guard_select_pair(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        select: &SelectArguments,
        sources: &[BoundSource],
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        let default_partner = match &select.probe {
            ProbeMark::Probed(id) if usize::from(*id) < 2_usize => usize::from(*id),
            ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => 1_usize,
        };
        let default_first = 1_usize - default_partner;
        let seeded_closure_blocks = default_first == 1_usize
            && matches!(sources.get(1_usize), Some(BoundSource::Node(up))
                if self.policies.exact.operator_name(PreparedNode::from((input.plan, *up)).call)
                    == OperatorName::Closure);
        let allow_short_circuit = if seeded_closure_blocks {
            Presence::Absent
        } else {
            Presence::Present
        };
        let first_src = sources.get(default_first)?;
        let second_src = sources.get(default_partner)?;
        if let Some(first_guard) =
            self.compile_rhs_guard_source(state, input, first_src, live_left, hit_live_left)
            && first_guard.need != NEED_ANY
        {
            let second_safety = self.classify_subgraph_safety(input.plan, second_src);
            if let Some(guarded) = self.attach_clean_sibling_guard(
                state,
                input,
                first_guard,
                second_safety,
                allow_short_circuit,
            ) {
                return Some(guarded);
            }
        }
        let first_safety = if let Some(target_left) = live_left
            && self.is_fault_free_live_left_span_chain(input.plan, first_src, target_left)
                == Presence::Present
        {
            *hit_live_left = Presence::Present;
            SubgraphSafety::CleanTreeOnly
        } else {
            self.classify_subgraph_safety(input.plan, first_src)
        };
        if matches!(
            first_safety,
            SubgraphSafety::CleanTreeOnly | SubgraphSafety::CleanWithCatalog(_)
        ) && let Some(second_guard) =
            self.compile_rhs_guard_source(state, input, second_src, live_left, hit_live_left)
            && second_guard.need != NEED_ANY
        {
            return self.attach_clean_sibling_guard(
                state,
                input,
                second_guard,
                first_safety,
                Presence::Absent,
            );
        }
        None
    }

    /// Reports whether `source` is a unary chain of `SpanBounds` / valid `SourceMatches` rooted at
    /// `live_left` (whose own-tree spans are validated on `ParseRecovery::Whole` files and cannot fault).
    fn is_fault_free_live_left_span_chain(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        target_left: PlanNodeId,
    ) -> Presence {
        let BoundSource::Node(mut cur) = *source else {
            return Presence::Absent;
        };
        let mut visited = FxHashSet::default();
        while visited.insert(cur) {
            if cur == target_left {
                return Presence::Present;
            }
            let prepared = PreparedNode::from((plan, cur));
            if prepared.scope != StepScope::PerFile {
                return Presence::Absent;
            }
            let [BoundSource::Node(upstream)] = prepared.sources else {
                return Presence::Absent;
            };
            match prepared.call {
                OperatorCall::SpanBounds(_) => {
                    cur = *upstream;
                }
                OperatorCall::SourceMatches(args) => {
                    if source_match::outputs_valid(args) != Presence::Present {
                        return Presence::Absent;
                    }
                    let Ok(compiled) = Regex::new(args.pattern.as_ref()) else {
                        return Presence::Absent;
                    };
                    if let OptionalColumn::Written(cap_name) = &args.capture
                        && !compiled
                            .capture_names()
                            .any(|name| name == Some(cap_name.as_ref()))
                    {
                        return Presence::Absent;
                    }
                    let Some(up_src) = prepared.sources.first() else {
                        return Presence::Absent;
                    };
                    let Proof::Proven(span_info) = self
                        .policies
                        .exact
                        .find_source_column(plan, up_src, &args.span)
                    else {
                        return Presence::Absent;
                    };
                    if span_info.kind != CellKind::Span {
                        return Presence::Absent;
                    }
                    cur = *upstream;
                }
                OperatorCall::Antijoin(_)
                | OperatorCall::AsOf(_)
                | OperatorCall::Axis(_)
                | OperatorCall::Base(_)
                | OperatorCall::Capture(_)
                | OperatorCall::Closure(_)
                | OperatorCall::Cycles(_)
                | OperatorCall::Difference(_)
                | OperatorCall::Extend(_)
                | OperatorCall::FitsRendered(_)
                | OperatorCall::Follow(_)
                | OperatorCall::GroupCount(_)
                | OperatorCall::GroupDigest(_)
                | OperatorCall::GroupMax(_)
                | OperatorCall::GroupMin(_)
                | OperatorCall::GroupOrdinal(_)
                | OperatorCall::Intersection(_)
                | OperatorCall::Order(_)
                | OperatorCall::OrderedDfs(_)
                | OperatorCall::OrderedMatch(_)
                | OperatorCall::Prefixes(_)
                | OperatorCall::Project(_)
                | OperatorCall::Rank(_)
                | OperatorCall::RenderSyntax(_)
                | OperatorCall::Replace(_)
                | OperatorCall::Rows(_)
                | OperatorCall::Select(_)
                | OperatorCall::SpanBetween(_)
                | OperatorCall::SubtreeClass(_)
                | OperatorCall::Union(_)
                | OperatorCall::Words(_)
                | OperatorCall::Worklist(_) => return Presence::Absent,
            }
        }
        Presence::Absent
    }

    /// Computes a disjunctive fault-safe guard across all branches of a `Union` RHS node.
    fn compute_rhs_guard_union(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        sources: &[BoundSource],
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        let mut acc_need = NEED_EMPTY;
        let mut acc_facts: Vec<FactSlot> = Vec::new();
        for src in sources {
            let branch =
                self.compile_rhs_guard_source(state, input, src, live_left, hit_live_left)?;
            if branch.need == NEED_ANY {
                return None;
            }
            acc_need = InternedNeed::from((
                &mut state.program,
                ScreenNeed::Either {
                    left: acc_need,
                    right: branch.need,
                },
            ))
            .0;
            acc_facts.extend_from_slice(&branch.extra_facts);
        }
        if acc_need == NEED_ANY {
            return None;
        }
        acc_facts.sort_unstable();
        acc_facts.dedup();
        Some(GuardWitness {
            need: acc_need,
            extra_facts: acc_facts.into_boxed_slice(),
        })
    }

    /// Computes a fault-safe guard for a unary RHS node.
    fn compute_rhs_guard_unary(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
        only_src: &BoundSource,
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        let summary = PreparedNode::from((input.plan, node)).summary;
        if !matches!(summary.fails, RowFailure::Never) {
            let up =
                self.compile_rhs_guard_source(state, input, only_src, live_left, hit_live_left)?;
            return (up.need != NEED_ANY).then_some(up);
        }
        let up_is_live_left = matches!(only_src, BoundSource::Node(up) if live_left == Some(*up));
        if up_is_live_left {
            *hit_live_left = Presence::Present;
        }
        let up_safety = if up_is_live_left {
            SubgraphSafety::UnsafeOther
        } else {
            self.classify_subgraph_safety(input.plan, only_src)
        };
        if matches!(
            up_safety,
            SubgraphSafety::CleanTreeOnly | SubgraphSafety::CleanWithCatalog(_)
        ) {
            let compiled = self.compile_node(state, input, node);
            if compiled.need != NEED_ANY
                && let Some(guarded) = self.attach_clean_sibling_guard(
                    state,
                    input,
                    GuardWitness {
                        need: compiled.need,
                        extra_facts: Box::new([]),
                    },
                    up_safety,
                    Presence::Absent,
                )
            {
                return Some(guarded);
            }
        }
        self.compile_rhs_guard_source(state, input, only_src, live_left, hit_live_left)
            .filter(|up| up.need != NEED_ANY)
    }

    /// Computes a fault-safe emptiness guard for an `Axis(from, relation, domain)` RHS node.
    fn compute_rhs_guard_axis(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        sources: &[BoundSource],
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        let from_src = sources.first()?;
        if let Some(from_guard) =
            self.compile_rhs_guard_source(state, input, from_src, live_left, hit_live_left)
            && from_guard.need != NEED_ANY
        {
            return Some(from_guard);
        }
        let rel_src = sources.get(1_usize)?;
        let dom_src = sources.get(2_usize)?;
        let from_is_live_left = matches!(from_src, BoundSource::Node(up) if live_left == Some(*up));
        if from_is_live_left {
            *hit_live_left = Presence::Present;
        }
        let from_safety = if from_is_live_left {
            SubgraphSafety::CleanTreeOnly
        } else {
            self.classify_subgraph_safety(input.plan, from_src)
        };
        if !matches!(
            from_safety,
            SubgraphSafety::CleanTreeOnly | SubgraphSafety::CleanWithCatalog(_)
        ) {
            return None;
        }
        let rel_safety = self.classify_subgraph_safety(input.plan, rel_src);
        if !matches!(
            rel_safety,
            SubgraphSafety::CleanTreeOnly | SubgraphSafety::CleanWithCatalog(_)
        ) {
            return None;
        }
        let dom_guard =
            self.compile_rhs_guard_source(state, input, dom_src, live_left, hit_live_left)?;
        if dom_guard.need == NEED_ANY {
            return None;
        }
        let with_from = self.attach_clean_sibling_guard(
            state,
            input,
            dom_guard,
            from_safety,
            Presence::Absent,
        )?;
        self.attach_clean_sibling_guard(state, input, with_from, rel_safety, Presence::Absent)
    }

    /// Computes a fault-safe emptiness guard for one deferred RHS node without memo lookup.
    fn compute_rhs_guard_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
        live_left: Option<PlanNodeId>,
        hit_live_left: &mut Presence,
    ) -> Option<GuardWitness> {
        if PreparedNode::from((input.plan, node)).scope != StepScope::PerFile {
            return None;
        }
        let sources = PreparedNode::from((input.plan, node)).sources;
        if sources.iter().any(|src| matches!(src, BoundSource::Other)) {
            return None;
        }
        let summary = PreparedNode::from((input.plan, node)).summary;
        let call = PreparedNode::from((input.plan, node)).call;
        let op_name = self.policies.exact.operator_name(call);

        if let SelectCall::Select(select) =
            SelectCall::from(PreparedNode::from((input.plan, node)).call)
            && sources.len() == 2_usize
        {
            return matches!(summary.fails, RowFailure::Never)
                .then(|| {
                    self.compute_rhs_guard_select_pair(
                        state,
                        input,
                        select,
                        sources,
                        live_left,
                        hit_live_left,
                    )
                })
                .flatten();
        }
        if op_name == OperatorName::Union {
            return (matches!(summary.fails, RowFailure::Never) && !sources.is_empty())
                .then(|| {
                    self.compute_rhs_guard_union(state, input, sources, live_left, hit_live_left)
                })
                .flatten();
        }
        if op_name == OperatorName::Axis {
            return matches!(summary.fails, RowFailure::Never)
                .then(|| {
                    self.compute_rhs_guard_axis(state, input, sources, live_left, hit_live_left)
                })
                .flatten();
        }
        if matches!(
            op_name,
            OperatorName::Antijoin
                | OperatorName::Difference
                | OperatorName::OrderedDfs
                | OperatorName::SubtreeClass
        ) {
            let Gate::AllOf(req) = &summary.gate else {
                return None;
            };
            let [primary_in] = req.0.as_ref() else {
                return None;
            };
            let primary_src = sources.get(usize::from(*primary_in))?;
            return self
                .compile_rhs_guard_source(state, input, primary_src, live_left, hit_live_left)
                .filter(|guard| guard.need != NEED_ANY);
        }
        if matches!(op_name, OperatorName::AsOf | OperatorName::OrderedMatch)
            && sources.len() == 2_usize
        {
            let (first_src, second_src) = (sources.first()?, sources.get(1_usize)?);
            let first_guard =
                self.compile_rhs_guard_source(state, input, first_src, live_left, hit_live_left)?;
            if first_guard.need == NEED_ANY {
                return None;
            }
            let second_safety = self.classify_subgraph_safety(input.plan, second_src);
            return self.attach_clean_sibling_guard(
                state,
                input,
                first_guard,
                second_safety,
                Presence::Present,
            );
        }
        if let [only_src] = sources {
            return self.compute_rhs_guard_unary(
                state,
                input,
                node,
                only_src,
                live_left,
                hit_live_left,
            );
        }
        None
    }

    /// Lazily compiles an `Antijoin(left, right)` node: compiles `sources[0]` first and skips
    /// compiling `sources[1]` completely unless `left` has a pure, depth-0 `ExactRowState`.
    fn compile_antijoin_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
        shape: &Shape,
        sources: &[BoundSource],
        summary: &StepSummary,
    ) -> NodeWitness {
        let Some(left_src) = sources.first() else {
            return NodeWitness {
                domain: DOMAIN_ANY,
                domain_column: None,
                anchor_column: None,
                edge_columns: None,
                need: NEED_ANY,
                exact: None,
                fact_slot: None,
            };
        };
        let left_w = self.compile_source(state, input, left_src, shape);
        let mut need = left_w.need;
        let dom_col = map_input_column(
            &summary.columns,
            InputNumber::from(0_usize),
            left_w.domain_column,
        );
        let anchor_col = map_anchor_column(
            &summary.columns,
            InputNumber::from(0_usize),
            dom_col,
            left_w.anchor_column,
        );
        let dom_state = NodeDomainState {
            domain: left_w.domain,
            domain_column: dom_col,
            anchor_column: anchor_col,
            edge_columns: map_edge_columns(
                &summary.columns,
                InputNumber::from(0_usize),
                left_w.edge_columns,
            ),
        };
        if dom_state.domain != DOMAIN_ANY {
            let some = ScreenNeed::Some(dom_state.domain);
            let InternedNeed(right) = (&mut state.program, some).into();
            let both = ScreenNeed::Both { left: need, right };
            need = InternedNeed::from((&mut state.program, both)).0;
        }
        let live_left = match left_src {
            BoundSource::Node(left_id) => Some(*left_id),
            BoundSource::Tree { .. } | BoundSource::Catalog { .. } | BoundSource::Other => None,
        };
        let mut hit_live = Presence::Absent;
        let exact = if summary.tests.is_empty()
            && matches!(summary.fails, RowFailure::Never)
            && let Some(left_exact) = &left_w.exact
            && is_guard_eligible_left(left_exact) == Presence::Present
            && let Some(right_src) = sources.get(1_usize)
            && let Some(rhs_guard) =
                self.compile_rhs_guard_source(state, input, right_src, live_left, &mut hit_live)
            && rhs_guard.need != NEED_ANY
            && rhs_guard.need != need
            && guard_uses_only_provider_facts(&state.program, &rhs_guard) == Presence::Present
        {
            let combined_guard = InternedNeed::from((
                &mut state.program,
                ScreenNeed::Either {
                    left: left_exact.guard,
                    right: rhs_guard.need,
                },
            ))
            .0;
            let extra_facts = merge_fact_slots(&left_exact.extra_facts, &rhs_guard.extra_facts);
            self.policies
                .exact
                .project_exact_from_input(
                    input.plan,
                    ExactProjectionSpec {
                        node,
                        kept_input: InputNumber::from(0_usize),
                        parent_row: left_exact,
                        out_domain: dom_state.domain,
                        guard: combined_guard,
                        extra_facts,
                        require_node_id: Presence::Present,
                    },
                )
                .into()
        } else {
            None
        };
        let witness = NodeWitness {
            domain: dom_state.domain,
            domain_column: dom_state.domain_column,
            anchor_column: dom_state.anchor_column,
            edge_columns: dom_state.edge_columns,
            need,
            exact,
            fact_slot: left_w.fact_slot,
        };
        let _old = state.nodes.insert(node, witness.clone());
        witness
    }

    /// Propagates the optional [`ExactRowState`] across a non-`Select`, non-`Antijoin` node.
    fn propagate_node_exact(
        &self,
        input: CompileInput<'_>,
        node: PlanNodeId,
        domain: DomainId,
        compiled_inputs: &[NodeWitness],
        exact_valid: PatternValidity,
    ) -> Option<ExactRowState> {
        if exact_valid != PatternValidity::Valid {
            return None;
        }
        let sources = PreparedNode::from((input.plan, node)).sources;
        let summary = PreparedNode::from((input.plan, node)).summary;
        if sources.len() == 1_usize
            && summary.tests.is_empty()
            && sources
                .first()
                .is_some_and(|src| !matches!(src, BoundSource::Node(_)))
        {
            return compiled_inputs.first()?.exact.clone();
        }
        if compiled_inputs.len() != 1_usize {
            return None;
        }
        let single_exact = [compiled_inputs.first()?.exact.as_ref()?];
        self.policies
            .exact
            .propagate_exact_row(input.plan, node, domain, &single_exact)
            .into()
    }

    /// Applies `Select` condition predicates and updates `dom_state` and `need` when `call` is `Select`.
    fn apply_select_overlay(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        input_domains: &mut [DomainId],
        dom_state: &mut NodeDomainState,
        need: &mut NeedId,
    ) -> SelectConditionResult {
        let cond_res = self.apply_select_condition(state, input, cx, input_domains, need);
        if cx.sources.len() == 1_usize
            && let Some(&updated_dom) = input_domains.first()
        {
            dom_state.domain = updated_dom;
        } else if let Some(JoinDomainResult {
            domain,
            column,
            edge_columns,
        }) = cond_res.join_result
        {
            dom_state.domain = domain;
            dom_state.domain_column = column;
            dom_state.edge_columns = edge_columns;
        } else if cx.all_of == Presence::Present
            && let Some(JoinDomainResult {
                domain,
                column,
                edge_columns,
            }) = select_output_join_domain(cx, input_domains, None)
        {
            dom_state.domain = domain;
            dom_state.domain_column = column;
            dom_state.edge_columns = edge_columns;
        } else {
            // Multi-source Select without a surviving projected node domain keeps gate.domain.
        }
        cond_res
    }

    /// Checks whether `span_name` on `node`'s single input traces to a file-validated span source.
    fn is_file_validated_span_input(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        span_name: &ColumnName,
    ) -> Presence {
        let sources = PreparedNode::from((plan, node)).sources;
        let Some(first_src) = sources.first() else {
            return Presence::Absent;
        };
        let Proof::Proven(info) = self
            .policies
            .exact
            .find_source_column(plan, first_src, span_name)
        else {
            return Presence::Absent;
        };
        if info.kind != CellKind::Span {
            return Presence::Absent;
        }
        let mut cur_node = node;
        let mut cur_input = InputNumber::from(0_usize);
        let mut cur_col = info.column;
        let mut visited = FxHashSet::default();
        while visited.insert((cur_node, cur_input, cur_col)) {
            let cur_sources = PreparedNode::from((plan, cur_node)).sources;
            match cur_sources.get(usize::from(cur_input)) {
                Some(BoundSource::Tree {
                    form: TreeForm::Elements | TreeForm::Places,
                    ..
                }) => return Presence::Present,
                Some(BoundSource::Catalog { relation, .. }) => {
                    return if self.policies.exact.scope_of(*relation) == RowScope::File {
                        Presence::Present
                    } else {
                        Presence::Absent
                    };
                }
                Some(BoundSource::Node(upstream)) => {
                    let up_prep = PreparedNode::from((plan, *upstream));
                    if up_prep.scope != StepScope::PerFile {
                        return Presence::Absent;
                    }
                    let Ok(col_idx) = usize::try_from(u32::from(cur_col)) else {
                        return Presence::Absent;
                    };
                    match up_prep.summary.columns.get(col_idx) {
                        Some(ColumnOrigin::Input { input, column }) => {
                            cur_node = *upstream;
                            cur_input = *input;
                            cur_col = *column;
                        }
                        Some(ColumnOrigin::Made) => {
                            let op = self.policies.exact.operator_name(up_prep.call);
                            return if matches!(
                                op,
                                OperatorName::SpanBetween | OperatorName::SourceMatches
                            ) {
                                Presence::Present
                            } else {
                                Presence::Absent
                            };
                        }
                        None => return Presence::Absent,
                    }
                }
                Some(
                    BoundSource::Tree {
                        form: TreeForm::Edges | TreeForm::TokenLinks,
                        ..
                    }
                    | BoundSource::Other,
                )
                | None => return Presence::Absent,
            }
        }
        Presence::Absent
    }

    /// Attaches a syntax-only monotone `ScreenNeed::SourceBytesMatch` for a file-local `source-matches`.
    fn apply_source_matches_overlay(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
        args: &SourceMatchesArguments,
        need: &mut NeedId,
    ) {
        if PreparedNode::from((input.plan, node)).scope != StepScope::PerFile {
            return;
        }
        if self.is_file_validated_span_input(input.plan, node, &args.span) != Presence::Present {
            return;
        }
        let Some(witness_pattern) = source_match::derive_source_bytes_witness(args) else {
            return;
        };
        let pat_slot = self.add_pattern(state, &PatternKey::SourceBytes(witness_pattern));
        if state
            .program
            .patterns
            .get(pat_slot.0)
            .map_or(PatternValidity::Refused, PatternValidity::from)
            != PatternValidity::Valid
        {
            return;
        }
        let bytes_need = InternedNeed::from((
            &mut state.program,
            ScreenNeed::SourceBytesMatch { pattern: pat_slot },
        ))
        .0;
        *need = InternedNeed::from((
            &mut state.program,
            ScreenNeed::Both {
                left: *need,
                right: bytes_need,
            },
        ))
        .0;
    }

    /// Applies witness overlays for non-`Select` operators (`Axis`, `SourceMatches`).
    fn apply_non_select_overlay(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: NonSelectOverlayCtx<'_>,
        dom_state: &mut NodeDomainState,
        need: &mut NeedId,
    ) {
        match cx.call {
            OperatorCall::Axis(axis) => {
                self.apply_axis_overlay(
                    &mut state.program,
                    input,
                    AxisCompileCtx {
                        node: cx.node,
                        axis,
                        compiled_inputs: cx.compiled_inputs,
                        input_domains: cx.input_domains,
                    },
                    dom_state,
                    need,
                );
            }
            OperatorCall::SourceMatches(args) => {
                self.apply_source_matches_overlay(state, input, cx.node, args, need);
            }
            OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::Base(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Words(_)
            | OperatorCall::Worklist(_) => {}
        }
    }

    /// Narrows `Axis(from, relation, direction, domain)` node domains and existence needs for in-file trees.
    fn apply_axis_overlay(
        &self,
        program: &mut WitnessProgram,
        input: CompileInput<'_>,
        cx: AxisCompileCtx<'_>,
        dom_state: &mut NodeDomainState,
        need: &mut NeedId,
    ) {
        let AxisCompileCtx {
            node,
            axis,
            compiled_inputs,
            input_domains,
        } = cx;
        let prepared = PreparedNode::from((input.plan, node));
        let sources = prepared.sources;
        let [from_src, rel_src, dom_src] = sources else {
            return;
        };
        let BoundSource::Tree {
            relation,
            form: TreeForm::Edges,
            ..
        } = rel_src
        else {
            return;
        };
        let expands = input
            .target
            .offers
            .get(relation)
            .map_or(Expansions::Included, |item| item.expands);
        let in_file_tree = self.policies.exact.covers_own_tree(*relation, expands)
            == TreeCoverage::OwnTree
            || matches!(
                self.policies.exact.fact_form(*relation),
                FactForm::NodeTable(_)
            );
        if !in_file_tree {
            return;
        }
        let (Some(from_w), Some(dom_w)) = (compiled_inputs.first(), compiled_inputs.get(2_usize))
        else {
            return;
        };
        let (Some(&from_dom), Some(&dom_dom)) = (input_domains.first(), input_domains.get(2_usize))
        else {
            return;
        };
        let id_name = ColumnName::from(String::from("id"));
        let id_matches = |src: &BoundSource, witness: &NodeWitness| {
            matches!(
                self.policies.exact.find_source_column(input.plan, src, &id_name),
                Proof::Proven(info) if info.kind == CellKind::Node && witness.domain_column == Some(info.column)
            )
        };
        if !id_matches(from_src, from_w) || !id_matches(dom_src, dom_w) {
            return;
        }
        let (from_narrow, rel_narrow) =
            narrow_axis_domains(program, axis.direction, from_dom, dom_dom, need);
        if from_narrow != DOMAIN_ANY {
            let some = InternedNeed::from((&mut *program, ScreenNeed::Some(from_narrow))).0;
            *need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: *need,
                    right: some,
                },
            ))
            .0;
        }
        if rel_narrow != DOMAIN_ANY {
            let some = InternedNeed::from((&mut *program, ScreenNeed::Some(rel_narrow))).0;
            *need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: *need,
                    right: some,
                },
            ))
            .0;
        }
        let mapped_from = map_input_column(
            &prepared.summary.columns,
            InputNumber::from(0_usize),
            from_w.domain_column,
        );
        if from_narrow != DOMAIN_ANY && mapped_from.is_some() {
            dom_state.domain = from_narrow;
            dom_state.domain_column = mapped_from;
        } else if rel_narrow != DOMAIN_ANY {
            let out_len = Shape::as_ref(prepared.shape).len();
            if let Some(rel_col) = out_len
                .checked_sub(1_usize)
                .and_then(|idx| col_from_index(Count::from(idx)))
            {
                dom_state.domain = rel_narrow;
                dom_state.domain_column = Some(rel_col);
            }
        } else {
            // Neither narrowed axis endpoint can be mapped to an output column.
        }
    }

    /// Resolves split-crossing `BoundKey`s through `ColumnOrigin::Input` provenance to raw
    /// catalog columns on `fact_slot`, returning a disjunctive `NeedId` only when every key maps
    /// to a symbol column of `fact_slot`.
    fn crossing_keys_need(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cross_node: PlanNodeId,
        fact_slot: FactSlot,
        keys: &[BoundKey],
    ) -> Option<NeedId> {
        let cross_summary = PreparedNode::from((input.plan, cross_node)).summary;
        let cross_shape = PreparedNode::from((input.plan, cross_node)).shape;
        let cross_cols = Shape::as_ref(cross_shape);
        let mut resolved_filters = Vec::with_capacity(keys.len());
        for key in keys {
            let Ok(col_idx) = usize::try_from(u32::from(key.column)) else {
                return None;
            };
            if cross_cols.get(col_idx).map(|col| col.kind) != Some(CellKind::Symbol) {
                return None;
            }
            let ColumnOrigin::Input {
                input: up_in,
                column: up_col,
            } = cross_summary.columns.get(col_idx)?
            else {
                return None;
            };
            let provenance = self.policies.exact.trace_column_provenance(
                input.plan,
                cross_node,
                *up_in,
                *up_col,
                &input.target.offers,
            );
            let ColumnProvenance::FactColumn {
                relation,
                column: raw_col,
            } = provenance
            else {
                return None;
            };
            if state.fact_by_relation.get(&relation) != Some(&fact_slot) {
                return None;
            }
            resolved_filters.push(FactColumnFilter {
                column: raw_col,
                literals: vec![key.word].into_boxed_slice(),
            });
        }
        let mut keys_need = NEED_EMPTY;
        for filter in resolved_filters {
            let f_dom = DomainId::from((
                &mut state.program,
                ScreenDomain::Fact {
                    slot: fact_slot,
                    filter: Some(filter),
                },
            ));
            let f_need = InternedNeed::from((&mut state.program, ScreenNeed::Some(f_dom))).0;
            keys_need = InternedNeed::from((
                &mut state.program,
                ScreenNeed::Either {
                    left: keys_need,
                    right: f_need,
                },
            ))
            .0;
        }
        Some(keys_need)
    }

    /// Compiles a split rule's crossing roots and optional single-origin domain roots.
    fn compile_split_binding(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        split_in: SplitBindingInput<'_>,
    ) {
        let SplitBindingInput {
            bound,
            entry,
            split,
            filled_reads,
            has_late_reads,
        } = split_in;
        let Ok(bound_crossings) = BoundCrossingsView::from((bound, entry.binding)).0 else {
            return;
        };
        let first_root = state.program.roots.len();
        let mut roots = Vec::with_capacity(split.crossing.len());
        let mut domain_roots = Vec::new();
        for (cross_idx, crossing) in split.crossing.iter().enumerate() {
            let Ok(cross_node) = BoundNodeView::from((bound, entry.binding, crossing.step)).0
            else {
                state.program.roots.truncate(first_root);
                return;
            };
            let mut witness = self.compile_node(state, input, cross_node);
            if let Some(bound_cross) = bound_crossings.get(cross_idx)
                && !bound_cross.keys.is_empty()
                && let Some(fact_slot) = witness.fact_slot
                && let Some(keys_need) =
                    self.crossing_keys_need(state, input, cross_node, fact_slot, &bound_cross.keys)
            {
                witness.need = InternedNeed::from((
                    &mut state.program,
                    ScreenNeed::Both {
                        left: witness.need,
                        right: keys_need,
                    },
                ))
                .0;
            }
            let root_idx = RootIndex(state.program.roots.len());
            state.program.roots.push(witness.need);
            roots.push(root_idx);
            let domain_step =
                Option::<StepNumber>::from(Proof::from(&crossing.bound)).or(match crossing.bound {
                    CrossingBound::BelowAncestorDomain(step) => Some(step),
                    CrossingBound::All
                    | CrossingBound::KeyedBy { .. }
                    | CrossingBound::Reachable(_) => None,
                });
            if let Some(domain_step) = domain_step {
                let Ok(dom_node) = BoundNodeView::from((bound, entry.binding, domain_step)).0
                else {
                    state.program.roots.truncate(first_root);
                    return;
                };
                let dom_witness = self.compile_node(state, input, dom_node);
                let dom_root = RootIndex(state.program.roots.len());
                state.program.roots.push(dom_witness.need);
                domain_roots.push(CrossingDomainRoot {
                    input: InputNumber::from(cross_idx),
                    root: dom_root,
                });
            }
        }
        let _old = state.program.by_binding.insert(
            entry.binding,
            BindingWitnessPlan {
                rule: entry.rule,
                roots: roots.into_boxed_slice(),
                crossing_count: Count::from(split.crossing.len()),
                domain_roots: domain_roots.into_boxed_slice(),
                filled_reads,
                has_late_reads,
            },
        );
    }

    /// Compiles one admitted binding into `state.program`.
    fn compile_binding(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        bound: &BoundPrograms,
        entry: AdmittedBinding,
    ) {
        let Ok(reads) = BoundReadsView::from((bound, entry.binding)).0 else {
            return;
        };
        let filled_reads: Box<[Relation]> = reads.filled.iter().map(|item| item.relation).collect();
        let has_late_reads = if !reads.declared.is_empty() || !reads.hosted.is_empty() {
            Presence::Present
        } else {
            Presence::Absent
        };
        let Ok(cut) = BoundCutView::from((bound, entry.binding)).0 else {
            return;
        };
        match cut {
            RuleCut::FileLocal => {
                let Ok(emit) = BoundEmitView::from((bound, entry.binding)).0 else {
                    return;
                };
                let witness = self.compile_node(state, input, emit.node);
                let root_idx = RootIndex(state.program.roots.len());
                state.program.roots.push(witness.need);
                if let Some(exact_row) = &witness.exact
                    && exact_emit_key_valid(exact_row, &emit.key) == Presence::Present
                    && let Proof::Proven(cert) =
                        self.policies
                            .exact
                            .build_certificate(&state.program, root_idx, exact_row)
                {
                    state.program.exact.push(cert);
                }
                let _old = state.program.by_binding.insert(
                    entry.binding,
                    BindingWitnessPlan {
                        rule: entry.rule,
                        roots: vec![root_idx].into_boxed_slice(),
                        crossing_count: Count::from(0_usize),
                        domain_roots: Box::new([]),
                        filled_reads,
                        has_late_reads,
                    },
                );
            }
            RuleCut::ProjectOnly => {
                let _old = state.program.by_binding.insert(
                    entry.binding,
                    BindingWitnessPlan {
                        rule: entry.rule,
                        roots: Box::new([]),
                        crossing_count: Count::from(0_usize),
                        domain_roots: Box::new([]),
                        filled_reads,
                        has_late_reads,
                    },
                );
            }
            RuleCut::Split(split) => {
                self.compile_split_binding(
                    state,
                    input,
                    SplitBindingInput {
                        bound,
                        entry,
                        split,
                        filled_reads,
                        has_late_reads,
                    },
                );
            }
        }
    }
}

/// Converts a `Count` column index to [`ColumnNumber`], returning `None` on overflow.
fn col_from_index(idx: Count) -> Option<ColumnNumber> {
    match u32::try_from(usize::from(idx)) {
        Ok(val) => Some(ColumnNumber::from(val)),
        Err(_) => None,
    }
}

/// Computes the initial output [`NodeDomainState`] from `summary`, `compiled_inputs`, and `input_domains`.
fn initial_node_domain(
    summary: &StepSummary,
    compiled_inputs: &[NodeWitness],
    input_domains: &[DomainId],
    gate_domain: DomainId,
) -> NodeDomainState {
    if let (Some(&only_dom), Some(only_w)) = (input_domains.first(), compiled_inputs.first())
        && compiled_inputs.len() == 1_usize
    {
        let dom_col = map_input_column(
            &summary.columns,
            InputNumber::from(0_usize),
            only_w.domain_column,
        );
        let anchor_col = map_anchor_column(
            &summary.columns,
            InputNumber::from(0_usize),
            dom_col,
            only_w.anchor_column,
        );
        NodeDomainState {
            domain: only_dom,
            domain_column: dom_col,
            anchor_column: anchor_col,
            edge_columns: map_edge_columns(
                &summary.columns,
                InputNumber::from(0_usize),
                only_w.edge_columns,
            ),
        }
    } else if let Gate::AllOf(req) = &summary.gate
        && let [single_in] = req.0.as_ref()
        && let (Some(&dom), Some(inp_w)) = (
            input_domains.get(usize::from(*single_in)),
            compiled_inputs.get(usize::from(*single_in)),
        )
    {
        let dom_col = map_input_column(&summary.columns, *single_in, inp_w.domain_column);
        let anchor_col =
            map_anchor_column(&summary.columns, *single_in, dom_col, inp_w.anchor_column);
        NodeDomainState {
            domain: dom,
            domain_column: dom_col,
            anchor_column: anchor_col,
            edge_columns: map_edge_columns(&summary.columns, *single_in, inp_w.edge_columns),
        }
    } else if matches!(summary.gate, Gate::AnyOf(_)) {
        let shared_col = compiled_inputs
            .first()
            .and_then(|first| first.domain_column)
            .filter(|&col| {
                compiled_inputs
                    .iter()
                    .all(|item| item.domain_column == Some(col))
            });
        NodeDomainState {
            domain: gate_domain,
            domain_column: shared_col,
            anchor_column: None,
            edge_columns: None,
        }
    } else {
        NodeDomainState {
            domain: gate_domain,
            domain_column: None,
            anchor_column: None,
            edge_columns: None,
        }
    }
}

/// Propagates an own-tree `Elements` anchor column through `origins`, falling back to any
/// surviving column originating from `input` when the original anchor column was projected away.
fn map_anchor_column(
    origins: &[ColumnOrigin],
    input: InputNumber,
    mapped_dom_col: Option<ColumnNumber>,
    source_anchor: Option<ColumnNumber>,
) -> Option<ColumnNumber> {
    let anchor = source_anchor?;
    mapped_dom_col
        .or_else(|| map_input_column(origins, input, Some(anchor)))
        .or_else(|| {
            origins.iter().enumerate().find_map(|(idx, origin)| {
                matches!(*origin, ColumnOrigin::Input { input: src_in, .. } if src_in == input)
                    .then(|| col_from_index(Count::from(idx)))
                    .flatten()
            })
        })
}

/// Extracts the column reference from a `col != ""` or `"" != col` expression.
fn extract_non_empty_text_column<'a>(
    left: &'a PlanExpression,
    right: &'a PlanExpression,
) -> Option<&'a ExpressionColumn> {
    match (left, right) {
        (PlanExpression::Column(col), PlanExpression::Literal(PlanConstant::Text(lit)))
        | (PlanExpression::Literal(PlanConstant::Text(lit)), PlanExpression::Column(col))
            if lit.as_ref().is_empty() =>
        {
            Some(col)
        }
        _ => None,
    }
}

/// Resolves the logical column ordinal of physical tree column `target_phys` in `columns`.
fn logical_tree_column(
    columns: &[ColumnNumber],
    target_phys: ColumnNumber,
) -> Option<ColumnNumber> {
    if columns.is_empty() {
        return Some(target_phys);
    }
    let idx = columns.iter().position(|&phys| phys == target_phys)?;
    col_from_index(Count::from(idx))
}

/// Maps an input column through a step's `ColumnOrigin` output list.
fn map_input_column(
    origins: &[ColumnOrigin],
    input: InputNumber,
    source_col: Option<ColumnNumber>,
) -> Option<ColumnNumber> {
    let target = source_col?;
    origins.iter().enumerate().find_map(|(idx, origin)| {
        if matches!(
            *origin,
            ColumnOrigin::Input {
                input: src_in,
                column: src_col
            } if src_in == input && src_col == target
        ) {
            col_from_index(Count::from(idx))
        } else {
            None
        }
    })
}

/// Preserves an own-tree `(parent, child)` edge column pair when both columns survive projection.
fn map_edge_columns(
    origins: &[ColumnOrigin],
    input: InputNumber,
    edges: Option<EdgeColumns>,
) -> Option<EdgeColumns> {
    let pair = edges?;
    let parent = map_input_column(origins, input, Some(pair.parent))?;
    let child = map_input_column(origins, input, Some(pair.child))?;
    Some(EdgeColumns { parent, child })
}

/// Flattens top-level `PlanExpression::And` conjuncts into `out` with their source tag.
fn flatten_tagged_conjuncts<'a>(
    expr: &'a PlanExpression,
    from_condition: Presence,
    out: &mut Vec<SelectConjunct<'a>>,
) {
    match expr {
        PlanExpression::And(pair) => {
            flatten_tagged_conjuncts(&pair.left, from_condition, out);
            flatten_tagged_conjuncts(&pair.right, from_condition, out);
        }
        PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => out.push(SelectConjunct {
            expr,
            from_condition,
        }),
    }
}

/// Reverses a comparator when swapping left and right operands.
const fn flip_comparator(cmp: Comparator) -> Comparator {
    match cmp {
        Comparator::Equal => Comparator::Equal,
        Comparator::NotEqual => Comparator::NotEqual,
        Comparator::Less => Comparator::Greater,
        Comparator::LessOrEqual => Comparator::GreaterOrEqual,
        Comparator::Greater => Comparator::Less,
        Comparator::GreaterOrEqual => Comparator::LessOrEqual,
    }
}

/// Extracts a whole integer constant from a `PlanExpression`.
fn extract_whole_number(expr: &PlanExpression) -> Option<WholeNumber> {
    match expr {
        PlanExpression::Number(PlanNumber::Whole(w))
        | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(w))) => Some(*w),
        PlanExpression::Number(PlanNumber::Fraction(_))
        | PlanExpression::Literal(
            PlanConstant::Text(_)
            | PlanConstant::Number(PlanNumber::Fraction(_))
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent,
        )
        | PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Or(_) => None,
    }
}

/// Extracts a [`NumberComparison`] from a binary comparison when one side is a column
/// and the other is a whole integer constant.
fn extract_number_comparison<'a>(
    comparator: Comparator,
    left: &'a PlanExpression,
    right: &'a PlanExpression,
) -> Option<NumberComparison<'a>> {
    match (left, right) {
        (PlanExpression::Column(column), rhs) => {
            extract_whole_number(rhs).map(|value| NumberComparison {
                column,
                value,
                comparator,
            })
        }
        (lhs, PlanExpression::Column(column)) => {
            extract_whole_number(lhs).map(|value| NumberComparison {
                column,
                value,
                comparator: flip_comparator(comparator),
            })
        }
        _ => None,
    }
}

/// Parses canonical `"true"` or `"false"` literal bytes under `Equal` or `NotEqual` into a [`FlagTarget`].
fn parse_flag_literal(comparator: Comparator, lit: &LiteralText) -> Option<FlagTarget> {
    let raw = lit.as_ref().as_bytes();
    if raw == FLAG_TRUE_BYTES {
        match comparator {
            Comparator::Equal => Some(FlagTarget::True),
            Comparator::NotEqual => Some(FlagTarget::False),
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => None,
        }
    } else if raw == FLAG_FALSE_BYTES {
        match comparator {
            Comparator::Equal => Some(FlagTarget::False),
            Comparator::NotEqual => Some(FlagTarget::True),
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => None,
        }
    } else {
        None
    }
}

/// Extracts a [`FlagComparison`] from an equality/inequality between a column and `"true"`/`"false"`.
fn extract_flag_comparison<'a>(
    comparator: Comparator,
    left: &'a PlanExpression,
    right: &'a PlanExpression,
) -> Option<FlagComparison<'a>> {
    match (left, right) {
        (PlanExpression::Column(column), PlanExpression::Literal(PlanConstant::Text(lit)))
        | (PlanExpression::Literal(PlanConstant::Text(lit)), PlanExpression::Column(column)) => {
            parse_flag_literal(comparator, lit).map(|target| FlagComparison { column, target })
        }
        _ => None,
    }
}

/// Extracts a non-empty list of whole numbers from the right-hand side of `PlanExpression::In`.
fn extract_whole_number_list(expr: &PlanExpression) -> Option<Vec<WholeNumber>> {
    match expr {
        PlanExpression::List(items) if !items.is_empty() => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(extract_whole_number(item)?);
            }
            Some(out)
        }
        PlanExpression::Literal(PlanConstant::List(items)) if !items.is_empty() => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let PlanConstant::Number(PlanNumber::Whole(w)) = item else {
                    return None;
                };
                out.push(*w);
            }
            Some(out)
        }
        PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => None,
    }
}

/// Mutable accumulator passed through 2-source `Select` join domain propagation.
struct JoinPropagateState<'a> {
    /// Per-input narrowed node domains.
    input_domains: &'a mut [DomainId],
    /// Accumulated file-level witness need.
    need: &'a mut NeedId,
    /// Optional parent-side domain implied by an own-tree `syntax-child` edge join.
    edge_parent_dom: Option<EdgeParentDomain>,
    /// Whether at least one join equality narrowed a node domain.
    join_narrowed: Presence,
}

/// Propagates domains for an own-tree `syntax-child` edge joined on `edge.parent = node.id`.
fn propagate_parent_edge_join(
    program: &mut WitnessProgram,
    join: ParentEdgeJoin,
    acc: &mut JoinPropagateState<'_>,
) {
    let children_of_node = if join.node_dom == DOMAIN_ANY {
        DOMAIN_ANY
    } else {
        DomainId::from((&mut *program, ScreenDomain::Children(join.node_dom)))
    };
    let child_dom = DomainId::from((
        &mut *program,
        ScreenDomain::Both {
            left: join.edge_dom,
            right: children_of_node,
        },
    ));
    let parents_of_edge = if join.edge_dom == DOMAIN_ANY {
        DOMAIN_ANY
    } else {
        DomainId::from((&mut *program, ScreenDomain::Parents(join.edge_dom)))
    };
    let parent_dom = DomainId::from((
        &mut *program,
        ScreenDomain::Both {
            left: join.node_dom,
            right: parents_of_edge,
        },
    ));
    if let Some(slot) = acc.input_domains.get_mut(usize::from(join.edge_in)) {
        *slot = child_dom;
    }
    if let Some(slot) = acc.input_domains.get_mut(usize::from(join.node_in)) {
        *slot = parent_dom;
    }
    acc.edge_parent_dom = Some(EdgeParentDomain {
        input: join.edge_in,
        column: join.edges.parent,
        child: join.edges.child,
        equated_child: None,
        domain: parent_dom,
    });
    if child_dom != DOMAIN_ANY {
        let some = InternedNeed::from((&mut *program, ScreenNeed::Some(child_dom))).0;
        *acc.need = InternedNeed::from((
            &mut *program,
            ScreenNeed::Both {
                left: *acc.need,
                right: some,
            },
        ))
        .0;
        acc.join_narrowed = Presence::Present;
    }
    if parent_dom != DOMAIN_ANY {
        let some = InternedNeed::from((&mut *program, ScreenNeed::Some(parent_dom))).0;
        *acc.need = InternedNeed::from((
            &mut *program,
            ScreenNeed::Both {
                left: *acc.need,
                right: some,
            },
        ))
        .0;
        acc.join_narrowed = Presence::Present;
    }
}

/// Records implied `EdgeParentDomain` when a `SameNode` join equates an own-tree edge's child.
fn record_same_node_edge_parent(
    program: &mut WitnessProgram,
    w_l: &NodeWitness,
    w_r: &NodeWitness,
    lhs: ResolvedSelectCol,
    rhs: ResolvedSelectCol,
    joined: DomainId,
    acc: &mut JoinPropagateState<'_>,
) {
    if joined == DOMAIN_ANY {
        return;
    }
    let edge_match = if let Some(edges) = w_l.edge_columns
        && edges.child == lhs.column
    {
        Some((lhs.input, edges, rhs))
    } else if let Some(edges) = w_r.edge_columns
        && edges.child == rhs.column
    {
        Some((rhs.input, edges, lhs))
    } else {
        None
    };
    if let Some((edge_in, edges, other)) = edge_match {
        let parent_dom = DomainId::from((&mut *program, ScreenDomain::Parents(joined)));
        acc.edge_parent_dom = Some(EdgeParentDomain {
            input: edge_in,
            column: edges.parent,
            child: edges.child,
            equated_child: Some(EquatedEndpoint {
                input: other.input,
                column: other.column,
            }),
            domain: parent_dom,
        });
    }
}

/// Propagates one node-equality conjunct across a 2-source `Select`, intersecting matching node
/// domains or traversing own-tree `syntax-child` parent/child edges, returning the matched join kind.
fn propagate_join_equality(
    program: &mut WitnessProgram,
    cx: SelectCompileCtx<'_>,
    lhs: ResolvedSelectCol,
    rhs: ResolvedSelectCol,
    acc: &mut JoinPropagateState<'_>,
) -> Option<ExactJoinKind> {
    let (lhs_idx, rhs_idx) = (usize::from(lhs.input), usize::from(rhs.input));
    let (Some(w_l), Some(w_r)) = (
        cx.compiled_inputs.get(lhs_idx),
        cx.compiled_inputs.get(rhs_idx),
    ) else {
        return None;
    };
    let (Some(&dom_l), Some(&dom_r)) = (
        acc.input_domains.get(lhs_idx),
        acc.input_domains.get(rhs_idx),
    ) else {
        return None;
    };
    // Case 1: Both sides equate their primary node-domain column (`l.id = r.id`).
    if w_l.domain_column == Some(lhs.column) && w_r.domain_column == Some(rhs.column) {
        let joined = DomainId::from((
            &mut *program,
            ScreenDomain::Both {
                left: dom_l,
                right: dom_r,
            },
        ));
        if let Some(slot) = acc.input_domains.get_mut(lhs_idx) {
            *slot = joined;
        }
        if let Some(slot) = acc.input_domains.get_mut(rhs_idx) {
            *slot = joined;
        }
        if joined != DOMAIN_ANY {
            let some = InternedNeed::from((&mut *program, ScreenNeed::Some(joined))).0;
            *acc.need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: *acc.need,
                    right: some,
                },
            ))
            .0;
            acc.join_narrowed = Presence::Present;
        }
        record_same_node_edge_parent(program, w_l, w_r, lhs, rhs, joined, acc);
        let (col0, col1) = if lhs_idx == 0_usize {
            (lhs.column, rhs.column)
        } else {
            (rhs.column, lhs.column)
        };
        return Some(ExactJoinKind::SameNode { col0, col1 });
    }
    // Case 2: One side is an own-tree `syntax-child` edge joined on `edge.parent = other.id`.
    let edge_join = if let Some(edges) = w_l.edge_columns
        && edges.parent == lhs.column
        && w_r.domain_column == Some(rhs.column)
    {
        Some(ParentEdgeJoin {
            edge_in: lhs.input,
            edges,
            edge_dom: dom_l,
            node_in: rhs.input,
            node_dom: dom_r,
        })
    } else if let Some(edges) = w_r.edge_columns
        && edges.parent == rhs.column
        && w_l.domain_column == Some(lhs.column)
    {
        Some(ParentEdgeJoin {
            edge_in: rhs.input,
            edges,
            edge_dom: dom_r,
            node_in: lhs.input,
            node_dom: dom_l,
        })
    } else {
        None
    };
    if let Some(join) = edge_join {
        propagate_parent_edge_join(program, join, acc);
        return Some(ExactJoinKind::ParentEdge {
            edge_in: join.edge_in,
            node_in: join.node_in,
        });
    }
    None
}

/// Chooses the narrowest surviving output [`JoinDomainResult`] from a 2-source `Select` join.
fn select_output_join_domain(
    cx: SelectCompileCtx<'_>,
    input_domains: &[DomainId],
    edge_parent_dom: Option<EdgeParentDomain>,
) -> Option<JoinDomainResult> {
    let projected_edge_parent = edge_parent_dom.and_then(|ep| {
        cx.summary_columns
            .iter()
            .enumerate()
            .find_map(|(out_idx, origin)| match *origin {
                ColumnOrigin::Input { input, column }
                    if input == ep.input && column == ep.column =>
                {
                    col_from_index(Count::from(out_idx))
                }
                ColumnOrigin::Input { .. } | ColumnOrigin::Made => None,
            })
    });
    for (out_idx, origin) in cx.summary_columns.iter().enumerate() {
        let ColumnOrigin::Input { input, column } = *origin else {
            continue;
        };
        let src_idx = usize::from(input);
        if let (Some(w), Some(&dom)) = (cx.compiled_inputs.get(src_idx), input_domains.get(src_idx))
            && w.domain_column == Some(column)
            && dom != DOMAIN_ANY
        {
            let out_col = col_from_index(Count::from(out_idx));
            let is_edge_child = edge_parent_dom.is_some_and(|ep| {
                (input == ep.input && column == ep.child)
                    || ep.equated_child == Some(EquatedEndpoint { input, column })
            });
            let edge_columns = if is_edge_child {
                projected_edge_parent
                    .zip(out_col)
                    .map(|(parent, child)| EdgeColumns { parent, child })
            } else {
                None
            };
            return Some(JoinDomainResult {
                domain: dom,
                column: out_col,
                edge_columns,
            });
        }
    }
    if let Some(ep) = edge_parent_dom
        && ep.domain != DOMAIN_ANY
        && let Some(out_parent) = projected_edge_parent
    {
        return Some(JoinDomainResult {
            domain: ep.domain,
            column: Some(out_parent),
            edge_columns: None,
        });
    }
    None
}

/// Applies a tree node-domain predicate (`kind`, `field`, or `text`) onto `gate` according to
/// `alignment`, intersecting `gate.domain` only when `alignment` proves matching node identity.
fn attach_aligned_tree_domain(
    program: &mut WitnessProgram,
    test_dom: DomainId,
    alignment: DomainColumnAlignment,
    allow_edge_parent: Presence,
    gate: &mut GateWitness,
) -> PatternValidity {
    match alignment {
        DomainColumnAlignment::SameNode => {
            gate.domain = DomainId::from((
                &mut *program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: test_dom,
                },
            ));
            PatternValidity::Valid
        }
        DomainColumnAlignment::EdgeParent if allow_edge_parent == Presence::Present => {
            let some_dom = InternedNeed::from((&mut *program, ScreenNeed::Some(test_dom))).0;
            gate.need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: some_dom,
                },
            ))
            .0;
            let parent_dom = if test_dom == DOMAIN_EMPTY {
                DOMAIN_EMPTY
            } else {
                DomainId::from((&mut *program, ScreenDomain::Parents(test_dom)))
            };
            gate.domain = DomainId::from((
                &mut *program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: parent_dom,
                },
            ));
            PatternValidity::Refused
        }
        DomainColumnAlignment::SameSpan => {
            let span_dom = if test_dom == DOMAIN_EMPTY {
                DOMAIN_EMPTY
            } else {
                DomainId::from((&mut *program, ScreenDomain::SameSpan(test_dom)))
            };
            gate.domain = DomainId::from((
                &mut *program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: span_dom,
                },
            ));
            PatternValidity::Refused
        }
        DomainColumnAlignment::EdgeParent | DomainColumnAlignment::Different => {
            let some_dom = InternedNeed::from((&mut *program, ScreenNeed::Some(test_dom))).0;
            gate.need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: some_dom,
                },
            ))
            .0;
            PatternValidity::Refused
        }
    }
}

/// Applies a wildcard-free kind, field, or source-text `GlobAny` test onto `gate`, intersecting
/// into `gate.domain` only when `meta.alignment` proves the tested column and `domain_column`
/// track the same node position (or parent/child of the same own-tree edge).
fn apply_exact_literal_test<C>(
    patterns: &C,
    program: &mut WitnessProgram,
    target: &CompileTarget,
    test: &StepTest,
    symbols: &FrozenDictionary,
    meta: StepColumnMeta,
    gate: &mut GateWitness,
) -> Option<PatternValidity>
where
    C: WordPatternsServicePort,
{
    match meta.provenance {
        ColumnProvenance::SyntaxKind => {
            if target.kinds.is_empty() {
                return Some(PatternValidity::Refused);
            }
            let literals = exact_literal_globs(patterns, test, symbols)?;
            let mut kind_dom = DOMAIN_EMPTY;
            for literal in literals {
                if let Some(&kind_bits) = target.kinds.get(&literal) {
                    let one = DomainId::from((&mut *program, ScreenDomain::Kind(kind_bits)));
                    kind_dom = DomainId::from((
                        &mut *program,
                        ScreenDomain::Either {
                            left: kind_dom,
                            right: one,
                        },
                    ));
                }
            }
            Some(attach_aligned_tree_domain(
                program,
                kind_dom,
                meta.alignment,
                Presence::Absent,
                gate,
            ))
        }
        ColumnProvenance::ChildField => {
            if target.fields.is_empty() {
                return Some(PatternValidity::Refused);
            }
            let literals = exact_literal_globs(patterns, test, symbols)?;
            if literals.iter().any(|lit| lit.0.is_empty()) {
                return Some(PatternValidity::Refused);
            }
            let mut field_dom = DOMAIN_EMPTY;
            for literal in literals {
                if let Some(&field_code) = target.fields.get(&literal)
                    && field_code != FieldCode::from(0_u16)
                {
                    let one = DomainId::from((&mut *program, ScreenDomain::Field(field_code)));
                    field_dom = DomainId::from((
                        &mut *program,
                        ScreenDomain::Either {
                            left: field_dom,
                            right: one,
                        },
                    ));
                }
            }
            Some(attach_aligned_tree_domain(
                program,
                field_dom,
                meta.alignment,
                Presence::Present,
                gate,
            ))
        }
        ColumnProvenance::SourceText if meta.col_kind != Some(CellKind::File) => {
            let literals = exact_literal_globs(patterns, test, symbols)?;
            let mut text_dom = DOMAIN_EMPTY;
            for literal in literals {
                let one = DomainId::from((&mut *program, ScreenDomain::Text(literal)));
                text_dom = DomainId::from((
                    &mut *program,
                    ScreenDomain::Either {
                        left: text_dom,
                        right: one,
                    },
                ));
            }
            Some(attach_aligned_tree_domain(
                program,
                text_dom,
                meta.alignment,
                Presence::Absent,
                gate,
            ))
        }
        ColumnProvenance::SourceText
        | ColumnProvenance::FactColumn { .. }
        | ColumnProvenance::Other => None,
    }
}

/// Reports whether `id` depends solely on syntax-tree properties (never reads filled facts).
fn is_syntax_only_domain(program: &WitnessProgram, id: DomainId) -> Presence {
    let mut stack = vec![id];
    while let Some(current) = stack.pop() {
        match program.domains.get(current.0) {
            Some(
                ScreenDomain::Fact { .. }
                | ScreenDomain::FactMatching { .. }
                | ScreenDomain::FactScalar { .. },
            ) => return Presence::Absent,
            Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                stack.push(*left);
                stack.push(*right);
            }
            Some(
                ScreenDomain::Parents(inner)
                | ScreenDomain::Children(inner)
                | ScreenDomain::Ancestors(inner)
                | ScreenDomain::Descendants(inner)
                | ScreenDomain::SameSpan(inner),
            ) => {
                stack.push(*inner);
            }
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Field(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::NonEmptyText
                | ScreenDomain::TextMatching { .. },
            )
            | None => {}
        }
    }
    Presence::Present
}

/// Attaches a compiled pattern onto a fact-column provenance target.
fn attach_fact_column_pattern(
    program: &mut WitnessProgram,
    pat_slot: PatternSlot,
    column: ColumnNumber,
    tested_fact_slot: TestedFactSlot,
    gate: &mut GateWitness,
    exact_valid: &mut PatternValidity,
) {
    match tested_fact_slot {
        TestedFactSlot::Aligned(slot) => {
            let m_need = InternedNeed::from((
                &mut *program,
                ScreenNeed::FactColumnMatches {
                    slot,
                    column,
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            ))
            .0;
            gate.need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: m_need,
                },
            ))
            .0;
            let m_dom = DomainId::from((
                &mut *program,
                ScreenDomain::FactMatching {
                    slot,
                    column,
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            ));
            gate.domain = DomainId::from((
                &mut *program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: m_dom,
                },
            ));
        }
        TestedFactSlot::Joined(slot) => {
            let m_need = InternedNeed::from((
                &mut *program,
                ScreenNeed::FactColumnMatches {
                    slot,
                    column,
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            ))
            .0;
            gate.need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: m_need,
                },
            ))
            .0;
            *exact_valid = PatternValidity::Refused;
        }
        TestedFactSlot::None => {
            *exact_valid = PatternValidity::Refused;
        }
    }
}

/// Attaches a compiled non-path pattern onto `(domain, need)` according to column provenance.
fn attach_pattern(
    program: &mut WitnessProgram,
    pat_slot: PatternSlot,
    meta: StepColumnMeta,
    gate: &mut GateWitness,
    exact_valid: &mut PatternValidity,
) {
    if let ColumnProvenance::FactColumn { column, .. } = meta.provenance {
        attach_fact_column_pattern(
            program,
            pat_slot,
            column,
            meta.tested_fact_slot,
            gate,
            exact_valid,
        );
    } else if meta.provenance == ColumnProvenance::SourceText {
        let narrowed_syntax_domain = meta.alignment == DomainColumnAlignment::SameNode
            && gate.domain != DOMAIN_ANY
            && is_syntax_only_domain(program, gate.domain) == Presence::Present;
        if !narrowed_syntax_domain {
            let m_need = InternedNeed::from((
                &mut *program,
                ScreenNeed::SyntaxMatches {
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            ))
            .0;
            gate.need = InternedNeed::from((
                &mut *program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: m_need,
                },
            ))
            .0;
        }
        if meta.alignment == DomainColumnAlignment::SameNode {
            let m_dom = DomainId::from((
                &mut *program,
                ScreenDomain::TextMatching {
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            ));
            gate.domain = DomainId::from((
                &mut *program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: m_dom,
                },
            ));
        } else {
            *exact_valid = PatternValidity::Refused;
        }
    } else {
        *exact_valid = PatternValidity::Refused;
    }
}

/// Checks whether a literal string is free of glob wildcard metacharacters (`* ? [ ] { } \`).
fn is_plain_text_literal(lit: &LiteralText) -> Presence {
    let has_wildcard = lit
        .as_ref()
        .as_bytes()
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'));
    if has_wildcard {
        Presence::Absent
    } else {
        Presence::Present
    }
}

/// Reports whether `expr` is a column-to-column equality comparison (`a.x = b.y`).
fn is_col_eq_col(expr: &PlanExpression) -> Presence {
    if matches!(
        expr,
        PlanExpression::Compare(cmp)
            if cmp.comparator == Comparator::Equal
                && matches!(
                    (cmp.left.as_ref(), cmp.right.as_ref()),
                    (PlanExpression::Column(_), PlanExpression::Column(_))
                )
    ) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether every `FactSlot` referenced by `guard` belongs to a per-file provider-filled
/// `WitnessFamily::Fact` relation (never an engine or project relation).
fn guard_uses_only_provider_facts(program: &WitnessProgram, guard: &GuardWitness) -> Presence {
    let mut slots: Vec<FactSlot> = guard.extra_facts.to_vec();
    program.collect_need_fact_slots(guard.need, &mut slots);
    let all_provider = slots.iter().all(|&slot| {
        program
            .facts
            .get(slot.0)
            .is_some_and(|fact| fact.family == WitnessFamily::Fact)
    });
    if all_provider {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Extracts [`PlainLiteralColumn`] when `expr` is an exact `GlobAny`/`Compare(Equal)`/`In`/same-column `Or`
/// matching `ryo_operators`'s `StepTest` extraction contract.
fn extract_plain_literal_column(expr: &PlanExpression) -> Option<PlainLiteralColumn<'_>> {
    match expr {
        PlanExpression::Or(pair) => {
            let mut lhs = extract_plain_literal_column(&pair.left)?;
            let rhs = extract_plain_literal_column(&pair.right)?;
            if lhs.column != rhs.column {
                return None;
            }
            lhs.literals.extend(rhs.literals);
            Some(lhs)
        }
        PlanExpression::Call(call) if call.function == Function::GlobAny => {
            let [PlanExpression::Column(col), pattern] = call.arguments.as_slice() else {
                return None;
            };
            let literals = match pattern {
                PlanExpression::List(items) if !items.is_empty() => {
                    let mut out = Vec::with_capacity(items.len());
                    for item in items {
                        let PlanExpression::Literal(PlanConstant::Text(lit)) = item else {
                            return None;
                        };
                        out.push(lit);
                    }
                    out
                }
                PlanExpression::Literal(PlanConstant::Text(lit)) => vec![lit],
                PlanExpression::And(_)
                | PlanExpression::Call(_)
                | PlanExpression::Column(_)
                | PlanExpression::Compare(_)
                | PlanExpression::In(_)
                | PlanExpression::List(_)
                | PlanExpression::Literal(_)
                | PlanExpression::Not(_)
                | PlanExpression::NotIn(_)
                | PlanExpression::Number(_)
                | PlanExpression::Or(_) => return None,
            };
            Some(PlainLiteralColumn {
                column: col,
                literals,
            })
        }
        PlanExpression::Compare(cmp) if cmp.comparator == Comparator::Equal => {
            let ((PlanExpression::Column(col), PlanExpression::Literal(PlanConstant::Text(lit)))
            | (PlanExpression::Literal(PlanConstant::Text(lit)), PlanExpression::Column(col))) =
                (cmp.left.as_ref(), cmp.right.as_ref())
            else {
                return None;
            };
            (is_plain_text_literal(lit) == Presence::Present).then(|| PlainLiteralColumn {
                column: col,
                literals: vec![lit],
            })
        }
        PlanExpression::In(pair) => {
            let (PlanExpression::Column(col), PlanExpression::List(items)) =
                (pair.left.as_ref(), pair.right.as_ref())
            else {
                return None;
            };
            if items.is_empty() {
                return None;
            }
            let mut literals = Vec::with_capacity(items.len());
            for item in items {
                let PlanExpression::Literal(PlanConstant::Text(lit)) = item else {
                    return None;
                };
                if is_plain_text_literal(lit) != Presence::Present {
                    return None;
                }
                literals.push(lit);
            }
            Some(PlainLiteralColumn {
                column: col,
                literals,
            })
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_) => None,
    }
}

/// Merges two `FactSlot` slices into a sorted, deduplicated boxed slice.
fn merge_fact_slots(left: &[FactSlot], right: &[FactSlot]) -> Box<[FactSlot]> {
    if left.is_empty() && right.is_empty() {
        return Box::new([]);
    }
    let mut merged = Vec::with_capacity(left.len().saturating_add(right.len()));
    merged.extend_from_slice(left);
    merged.extend_from_slice(right);
    merged.sort_unstable();
    merged.dedup();
    merged.into_boxed_slice()
}

/// Checks whether `row` meets the strict left-hand soundness preconditions for guarded `Antijoin`
/// propagation (`Pure` derivation, non-`Any` domain, all depth-0 certifiable columns, and node identity).
fn is_guard_eligible_left(row: &ExactRowState) -> Presence {
    let eligible = row.nodes != DOMAIN_ANY
        && row.derivation == RowDerivation::Pure
        && row
            .columns
            .iter()
            .all(|col| col.depth == TreeDepth(0_u8) && !matches!(col.field, ExactField::Other))
        && row
            .columns
            .iter()
            .any(|col| col.field == ExactField::Location(LocationColumn::Node));
    if eligible {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Checks that a guarded exact emit has node identity covering its emit key columns.
fn exact_emit_key_valid(row: &ExactRowState, emit_key: &[ColumnNumber]) -> Presence {
    if row.guard == NEED_EMPTY {
        return Presence::Present;
    }
    let has_node = row.columns.iter().any(|col| {
        col.depth == TreeDepth(0_u8) && col.field == ExactField::Location(LocationColumn::Node)
    });
    if !has_node {
        return Presence::Absent;
    }
    let valid = emit_key
        .iter()
        .all(|&col| match usize::try_from(u32::from(col)) {
            Ok(idx) => row.columns.get(idx).is_some_and(|exact_col| {
                exact_col.depth == TreeDepth(0_u8)
                    && matches!(exact_col.field, ExactField::Location(_))
            }),
            Err(_) => false,
        });
    if valid {
        Presence::Present
    } else {
        Presence::Absent
    }
}

impl<C, A, Desc, I, W> BindingRequirementsServicePort
    for CompileRequirementsReader<'_, CompileService<CompilePolicies<C, A, Desc, I>>, W>
where
    C: WordPatternsServicePort,
    A: ExactServicePort + Send + Sync,
    Desc: Description + Send + Sync,
    I: Instruments,
    W: SourceWordsServicePort,
{
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        A::Requirements::from((&self.owner.policies.exact, self.classifier))
            .derive_binding_requirements(programs, requirements, bound, admitted, target)
    }
}

impl<C, A, Desc, I> CompileServicePort for CompileService<CompilePolicies<C, A, Desc, I>>
where
    C: WordPatternsServicePort,
    A: RelationFactsServicePort + Send + Sync,
    Desc: Description + Send + Sync,
    I: Instruments,
{
    type Analysis = A;
    type Requirements<'a, W>
        = CompileRequirementsReader<'a, Self, W>
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a,
        Self::Analysis: ExactServicePort;
    fn is_provider_filled_for_file(&self, relation: Relation) -> Presence {
        if self.policies.exact.scope_of(relation) == RowScope::File
            && self.policies.description.class_of(relation) != Class::Engine
            && matches!(
                self.policies.exact.fact_form(relation),
                FactForm::Filled { .. }
            )
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
    fn compile_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
    ) -> NodeWitness
    where
        A: ExactServicePort,
    {
        if let Some(cached) = state.nodes.get(&node) {
            return cached.clone();
        }
        let prepared = PreparedNode::from((input.plan, node));
        let (shape, sources) = (prepared.shape, prepared.sources);
        let (summary, call) = (prepared.summary, prepared.call);
        if self.policies.exact.operator_name(call) == OperatorName::Antijoin
            && sources.len() == 2_usize
            && matches!(&summary.gate, Gate::AllOf(req) if req.0.as_ref() == [InputNumber::from(0_usize)])
        {
            return self.compile_antijoin_node(state, input, node, shape, sources, summary);
        }
        let compiled_inputs: Vec<NodeWitness> = sources
            .iter()
            .map(|src| self.compile_source(state, input, src, shape))
            .collect();
        let input_gates: Vec<GateWitness> = compiled_inputs
            .iter()
            .map(|item| GateWitness {
                domain: item.domain,
                need: item.need,
            })
            .collect();
        let mut gate = combine_gate_witnesses(&mut state.program, &summary.gate, &input_gates);
        let mut input_domains: Vec<DomainId> = compiled_inputs.iter().map(|w| w.domain).collect();
        let exact_valid = self.apply_node_step_tests(
            state,
            input,
            node,
            &compiled_inputs,
            &mut input_domains,
            &mut gate.need,
        );
        let mut dom_state =
            initial_node_domain(summary, &compiled_inputs, &input_domains, gate.domain);
        let mut need = gate.need;
        let exact = if let SelectCall::Select(select) = SelectCall::from(call) {
            let cx = SelectCompileCtx {
                node,
                select,
                sources,
                compiled_inputs: &compiled_inputs,
                summary_columns: &summary.columns,
                step_tests: &summary.tests,
                exact_valid,
                all_of: if matches!(summary.gate, Gate::AllOf(_)) {
                    Presence::Present
                } else {
                    Presence::Absent
                },
            };
            let cond_res = self.apply_select_overlay(
                state,
                input,
                cx,
                &mut input_domains,
                &mut dom_state,
                &mut need,
            );
            self.propagate_select_exact(state, input, cx, &input_domains, dom_state, cond_res)
        } else {
            self.apply_non_select_overlay(
                state,
                input,
                NonSelectOverlayCtx {
                    node,
                    call,
                    compiled_inputs: &compiled_inputs,
                    input_domains: &input_domains,
                },
                &mut dom_state,
                &mut need,
            );
            self.propagate_node_exact(input, node, dom_state.domain, &compiled_inputs, exact_valid)
        };
        if dom_state.domain != DOMAIN_ANY {
            let some = ScreenNeed::Some(dom_state.domain);
            let InternedNeed(right) = (&mut state.program, some).into();
            let both = ScreenNeed::Both { left: need, right };
            need = InternedNeed::from((&mut state.program, both)).0;
        }
        let fact_slot = if let [single] = compiled_inputs.as_slice() {
            single.fact_slot
        } else {
            None
        };
        let witness = NodeWitness {
            domain: dom_state.domain,
            domain_column: dom_state.domain_column,
            anchor_column: dom_state.anchor_column,
            edge_columns: dom_state.edge_columns,
            need,
            exact,
            fact_slot,
        };
        let _old = state.nodes.insert(node, witness.clone());
        witness
    }
    fn compile_witness_roots(
        &self,
        programs: &Programs,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
        target: &CompileTarget,
        scope_tag: ScopeTag,
    ) -> WitnessProgram
    where
        A: ExactServicePort,
    {
        let start = self
            .policies
            .instruments
            .enter(ScreenPoint::PrepareRoots.into());
        let input = CompileInput {
            loaded: programs,
            plan: BoundPlanView::from(bound).0,
            target,
        };
        let mut state = CompileState::with_scope(scope_tag);
        for &entry in admitted {
            self.compile_binding(&mut state, input, bound, entry);
        }
        self.policies.instruments.leave(start, &[]);
        state.program
    }
    fn collect_asked_first(
        &self,
        program: &WitnessProgram,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
    ) -> Box<[Relation]>
    where
        A: ExactServicePort,
    {
        if program.facts.is_empty() {
            return Box::new([]);
        }
        let root_slots = collect_all_root_fact_slots(program);
        if root_slots.is_empty() {
            return Box::new([]);
        }
        let any_gate_filled = admitted.iter().any(|entry| {
            BoundGateReadsView::from((bound, entry.binding))
                .0
                .is_ok_and(|gate| !gate.gate_filled.is_empty())
        });
        let mut asked_inline: [Option<Relation>; INLINE_ASKED_RELATIONS] =
            [None; INLINE_ASKED_RELATIONS];
        let mut asked_len = 0_usize;
        let mut asked_overflow: Vec<Relation> = Vec::new();
        for slot in root_slots {
            if let Some(fact) = program.facts.get(slot.0)
                && fact.available == FactAvailability::Available
                && self.is_provider_filled_for_file(fact.relation) == Presence::Present
                && (!any_gate_filled
                    || admitted.iter().any(|entry| {
                        BoundGateReadsView::from((bound, entry.binding))
                            .0
                            .is_ok_and(|gate| {
                                gate.gate_filled
                                    .iter()
                                    .any(|filled| filled.relation == fact.relation)
                            })
                    }))
            {
                if asked_overflow.is_empty() {
                    let seen = asked_inline
                        .get(..asked_len)
                        .is_some_and(|slice| slice.contains(&Some(fact.relation)));
                    if !seen {
                        if let Some(slot_ref) = asked_inline.get_mut(asked_len) {
                            *slot_ref = Some(fact.relation);
                            asked_len += 1_usize;
                        } else {
                            asked_overflow.extend(asked_inline.iter().flatten().copied());
                            asked_overflow.push(fact.relation);
                        }
                    }
                } else if !asked_overflow.contains(&fact.relation) {
                    asked_overflow.push(fact.relation);
                } else {
                    // Already recorded in overflow list.
                }
            }
        }
        if asked_overflow.is_empty() {
            let mut out = Vec::with_capacity(asked_len);
            if let Some(slice) = asked_inline.get(..asked_len) {
                for relation in slice.iter().flatten().copied() {
                    out.push(relation);
                }
            }
            out.sort_unstable();
            return out.into_boxed_slice();
        }
        asked_overflow.sort_unstable();
        asked_overflow.into_boxed_slice()
    }
}

/// Collects every deduplicated `FactSlot` reachable from `program.roots` in linear `O(V + E)` time.
fn collect_all_root_fact_slots(program: &WitnessProgram) -> Vec<FactSlot> {
    let mut root_slots: Vec<FactSlot> = Vec::new();
    let mut seen_needs = vec![false; program.needs.len()];
    let mut seen_domains = vec![false; program.domains.len()];
    let mut need_stack: Vec<NeedId> = program.roots.clone();
    let mut domain_stack: Vec<DomainId> = Vec::new();
    while let Some(current) = need_stack.pop() {
        if let Some(flag) = seen_needs.get_mut(current.0) {
            if *flag {
                continue;
            }
            *flag = true;
        }
        match program.needs.get(current.0) {
            Some(ScreenNeed::Some(domain)) => domain_stack.push(*domain),
            Some(
                ScreenNeed::RowExists(slot)
                | ScreenNeed::FactColumnMatches { slot, .. }
                | ScreenNeed::FactColumnScalar { slot, .. },
            ) => root_slots.push(*slot),
            Some(ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right }) => {
                need_stack.extend([*left, *right]);
            }
            Some(ScreenNeed::Terms { terms, .. }) => {
                need_stack.extend(terms.iter().copied());
            }
            Some(
                ScreenNeed::Any
                | ScreenNeed::Empty
                | ScreenNeed::PathMatches { .. }
                | ScreenNeed::SyntaxMatches { .. }
                | ScreenNeed::SourceBytesMatch { .. }
                | ScreenNeed::InvalidPattern(_),
            )
            | None => {}
        }
    }
    while let Some(current) = domain_stack.pop() {
        if let Some(flag) = seen_domains.get_mut(current.0) {
            if *flag {
                continue;
            }
            *flag = true;
        }
        match program.domains.get(current.0) {
            Some(
                ScreenDomain::Fact { slot, .. }
                | ScreenDomain::FactMatching { slot, .. }
                | ScreenDomain::FactScalar { slot, .. },
            ) => root_slots.push(*slot),
            Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                domain_stack.extend([*left, *right]);
            }
            Some(
                ScreenDomain::Parents(inner)
                | ScreenDomain::Children(inner)
                | ScreenDomain::Ancestors(inner)
                | ScreenDomain::Descendants(inner)
                | ScreenDomain::SameSpan(inner),
            ) => {
                domain_stack.push(*inner);
            }
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Field(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::NonEmptyText
                | ScreenDomain::TextMatching { .. },
            )
            | None => {}
        }
    }
    root_slots.sort_unstable();
    root_slots.dedup();
    root_slots
}

/// Collects every `StepNumber` referenced by a [`NodeDemand`] tree.
fn collect_demand_steps(demand: &NodeDemand, out: &mut Vec<StepNumber>) {
    match demand {
        NodeDemand::Column { step, .. } => out.push(*step),
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => collect_demand_steps(inner, out),
        NodeDemand::Union(items) => {
            for item in items {
                collect_demand_steps(item, out);
            }
        }
    }
}

/// A crossing has a unique source only when all its demands name that step.
impl From<&CrossingBound> for Proof<StepNumber> {
    fn from(bound: &CrossingBound) -> Self {
        let nodes = match bound {
            CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => nodes,
            CrossingBound::All | CrossingBound::BelowAncestorDomain(_) => return Proof::Unproven,
        };
        let mut steps = Vec::new();
        collect_demand_steps(nodes, &mut steps);
        steps.sort_unstable();
        steps.dedup();
        match steps.as_slice() {
            [step] => Proof::Proven(*step),
            _ => Proof::Unproven,
        }
    }
}
impl From<(&WitnessProgram, DomainId, NeedId)> for CertificateFacts {
    fn from((program, nodes, guard): (&WitnessProgram, DomainId, NeedId)) -> Self {
        let mut slots = Vec::new();
        program.collect_fact_slots(nodes, &mut slots);
        program.collect_need_fact_slots(guard, &mut slots);
        Self(slots)
    }
}

impl Debug for ClauseCollectionInput<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), FmtError> {
        Debug::fmt(&(self.symbols, self.offers, self.word_columns), f)
    }
}
