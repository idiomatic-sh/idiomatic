// ignore: idiomatic.arch/file-length - Cohesive witness compiler combining WitnessProgram operations, algebra simplification, node compilation, and root preparation under one WitnessCompiler impl.
//! Step-level witness compiler, inherent `WitnessProgram` operations, and root compilation.

use super::types::{
    BindingWitnessPlan, CompileInput, CompileState, CompileTarget, CrossingDomainRoot, DOMAIN_ANY,
    DOMAIN_EMPTY, DomainId, EdgeColumns, ExactEligibility, ExactRowState, FactAvailability,
    FactColumnFilter, FactScalarTest, FactSlot, FlagTarget, GateWitness, NEED_ANY, NEED_EMPTY,
    NeedId, NodeWitness, PatternSlot, Polarity, RootIndex, ScopeTag, ScreenDomain, ScreenNeed,
    SyntaxOnlyFlag, TargetOffer, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compact::service::compact_and_optimize;
use crate::screen::concepts::cost::service::schedule_program;
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::service::{ExactAnalyzer, base_exact_row, build_certificate};
use crate::screen::concepts::exact::types::{ColumnProvenance, DomainColumnAlignment};
use crate::screen::concepts::patterns::service::{PatternCompiler, pattern_validity};
use crate::screen::concepts::patterns::types::{PatternKey, PatternText, PatternValidity};
use crate::screen::concepts::roots::service::{AdmittedBinding, single_domain_step};
use crate::screen::constants::{FLAG_FALSE_BYTES, FLAG_TRUE_BYTES};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::FxHashMap;
use ryo_operators::{
    BoundSource, ColumnOrigin, Comparator, Compare, ExpressionColumn, Function, Gate, InputNumber,
    LiteralText, OperatorCall, OperatorCatalog, PlanConstant, PlanExpression, PlanNodeId,
    PlanNumber, RowCondition, SelectArguments, SourceAlias, StepTest, TreeForm, WholeNumber,
};
use ryo_plan::{CrossingBound, Cut, RuleCut};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{
    Catalog, Class, Description, Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage,
    TreeReading,
};
use ryo_symbols::{FrozenDictionary, Lookup as _};
use ryo_table::{CellKind, ColumnNumber, Count};
use ryo_tree::{FieldCode, Presence};
use std::collections::BTreeSet;

impl WitnessProgram {
    /// Constructs an empty witness program containing only canonical `Any` and `Empty` slots.
    #[must_use = "Use the empty WitnessProgram when no rules are admitted."]
    pub(crate) fn empty() -> Self {
        Self {
            domains: vec![ScreenDomain::Any, ScreenDomain::Empty],
            needs: vec![ScreenNeed::Any, ScreenNeed::Empty],
            facts: Vec::new(),
            patterns: Vec::new(),
            roots: Vec::new(),
            exact: Vec::new(),
            edges: vec![None, None],
            syntax_only: vec![SyntaxOnlyFlag::SyntaxOnly, SyntaxOnlyFlag::SyntaxOnly],
            by_binding: FxHashMap::default(),
            scope_tag: ScopeTag(0_u64),
        }
    }

    /// Orders tests by family cost, visiting exact outputs first, then roots, compacting and grouping.
    pub fn arrange_by(&mut self, price: impl Fn(WitnessFamily) -> Count) {
        let state = self;
        let need_costs = schedule_program(state, price);
        compact_and_optimize(state, &need_costs);
    }

    /// Collects every `FactSlot` referenced by `domain` into `slots` (sorted and deduplicated).
    pub(crate) fn collect_fact_slots(&self, domain: DomainId, slots: &mut Vec<FactSlot>) {
        let mut stack = vec![domain];
        while let Some(current) = stack.pop() {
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
                Some(ScreenDomain::Parents(inner) | ScreenDomain::Children(inner)) => {
                    stack.push(*inner);
                }
                Some(
                    ScreenDomain::Any
                    | ScreenDomain::Empty
                    | ScreenDomain::HasParent
                    | ScreenDomain::Kind(_)
                    | ScreenDomain::Field(_)
                    | ScreenDomain::Text(_)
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
    #[must_use = "Pass CompileState into WitnessCompiler methods to build a WitnessProgram."]
    pub(crate) fn with_scope(scope_tag: ScopeTag) -> Self {
        let mut program = WitnessProgram::empty();
        program.scope_tag = scope_tag;
        Self {
            program,
            fact_by_relation: FxHashMap::default(),
            pattern_by_key: FxHashMap::default(),
            nodes: FxHashMap::default(),
        }
    }
}

/// Simplifies and interns one node domain instruction inside `program`.
pub(crate) fn add_domain_inst(program: &mut WitnessProgram, domain: ScreenDomain) -> DomainId {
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
        ScreenDomain::Either { left, right } if left == DOMAIN_EMPTY || left == right => {
            return right;
        }
        ScreenDomain::Either { left, right } if right == DOMAIN_EMPTY => return left,
        ScreenDomain::HasParent
        | ScreenDomain::Kind(_)
        | ScreenDomain::Field(_)
        | ScreenDomain::Text(_)
        | ScreenDomain::TextMatching { .. }
        | ScreenDomain::Fact { .. }
        | ScreenDomain::FactMatching { .. }
        | ScreenDomain::FactScalar { .. }
        | ScreenDomain::Both { .. }
        | ScreenDomain::Either { .. }
        | ScreenDomain::Parents(_)
        | ScreenDomain::Children(_) => {}
    }
    let state = program;
    let id = DomainId(state.domains.len());
    state.domains.push(domain);
    id
}

/// Simplifies and interns one file need instruction inside `program`.
pub(crate) fn add_need_inst(program: &mut WitnessProgram, need: ScreenNeed) -> NeedId {
    match need {
        ScreenNeed::Any => return NEED_ANY,
        ScreenNeed::Empty => return NEED_EMPTY,
        ScreenNeed::Some(domain) if domain == DOMAIN_ANY => return NEED_ANY,
        ScreenNeed::Some(domain) if domain == DOMAIN_EMPTY => return NEED_EMPTY,
        ScreenNeed::Both { left, right } if left == NEED_EMPTY || right == NEED_EMPTY => {
            return NEED_EMPTY;
        }
        ScreenNeed::Both { left, right } if left == NEED_ANY || left == right => return right,
        ScreenNeed::Both { left, right } if right == NEED_ANY => return left,
        ScreenNeed::Either { left, right } if left == NEED_ANY || right == NEED_ANY => {
            return NEED_ANY;
        }
        ScreenNeed::Either { left, right } if left == NEED_EMPTY || left == right => {
            return right;
        }
        ScreenNeed::Either { left, right } if right == NEED_EMPTY => return left,
        ScreenNeed::Some(_)
        | ScreenNeed::Both { .. }
        | ScreenNeed::Either { .. }
        | ScreenNeed::Terms { .. }
        | ScreenNeed::PathMatches { .. }
        | ScreenNeed::SyntaxMatches { .. }
        | ScreenNeed::RowExists(_)
        | ScreenNeed::FactColumnMatches { .. }
        | ScreenNeed::FactColumnScalar { .. }
        | ScreenNeed::InvalidPattern(_) => {}
    }
    let state = program;
    let id = NeedId(state.needs.len());
    state.needs.push(need);
    id
}

/// Combines upstream `(domain, need)` pairs according to `Gate`.
pub(crate) fn combine_gate_witnesses(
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
                    acc_need = add_need_inst(
                        program,
                        ScreenNeed::Both {
                            left: acc_need,
                            right: item.need,
                        },
                    );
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
                    acc_need = add_need_inst(
                        program,
                        ScreenNeed::Either {
                            left: acc_need,
                            right: item.need,
                        },
                    );
                    acc_dom = add_domain_inst(
                        program,
                        ScreenDomain::Either {
                            left: acc_dom,
                            right: item.domain,
                        },
                    );
                }
            }
            GateWitness {
                domain: acc_dom,
                need: acc_need,
            }
        }
    }
}

/// Returns exact wildcard-free literal spellings when `test` is a plain `GlobAny` test.
#[must_use = "Use the returned PatternText list for direct kind, field, or text literal witnesses."]
pub(crate) fn exact_literal_globs(
    test: &StepTest,
    symbols: &FrozenDictionary,
) -> Option<Vec<PatternText>> {
    if test.function != Function::GlobAny || test.literals.is_empty() {
        return None;
    }
    let mut literals = Vec::with_capacity(test.literals.len());
    for &word in &test.literals {
        let raw: &[u8] = symbols.text(word).into();
        if raw
            .iter()
            .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'))
        {
            return None;
        }
        literals.push(PatternText(
            String::from_utf8_lossy(raw).into_owned().into_boxed_str(),
        ));
    }
    Some(literals)
}

/// Extracts a [`PatternKey`] from a static `StepTest` when it uses glob or regex matching.
#[must_use = "Compile the returned PatternKey into the WitnessProgram pattern table."]
pub(crate) fn build_pattern_key(test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey> {
    match test.function {
        Function::GlobAny => {
            let mut globs = Vec::with_capacity(test.literals.len());
            for &word in &test.literals {
                let raw: &[u8] = symbols.text(word).into();
                globs.push(LiteralText::from(String::from_utf8_lossy(raw).into_owned()));
            }
            if globs.is_empty() {
                None
            } else {
                Some(PatternKey::Globs(globs.into_boxed_slice()))
            }
        }
        Function::Matches => {
            let first = *test.literals.first()?;
            let raw: &[u8] = symbols.text(first).into();
            Some(PatternKey::Regex(PatternText(
                String::from_utf8_lossy(raw).into_owned().into_boxed_str(),
            )))
        }
        Function::StartsWith
        | Function::EndsWith
        | Function::NumericGreaterOrEqual
        | Function::NaturalLess
        | Function::FloatTextGreaterOrEqual => {
            let first = *test.literals.first()?;
            let raw: &[u8] = symbols.text(first).into();
            Some(PatternKey::Bound {
                function: test.function,
                literal: PatternText(String::from_utf8_lossy(raw).into_owned().into_boxed_str()),
            })
        }
        Function::Camel
        | Function::Concat
        | Function::IntegerSuccessor
        | Function::Kebab
        | Function::Lower
        | Function::Pascal
        | Function::Snake => None,
    }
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
    /// Optional fact slot when the input originates from a single catalog fact table.
    fact_slot: Option<FactSlot>,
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

/// Borrowed fields of a `BoundSource::Tree` passed to [`WitnessCompiler::compile_tree_source`].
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
    /// Whether this step's gate requires every input (`Gate::AllOf`).
    all_of: Presence,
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

/// Parent-side node domain implied by an own-tree `syntax-child` edge join.
#[derive(Clone, Copy)]
struct EdgeParentDomain {
    /// Input ordinal carrying the edge table.
    input: InputNumber,
    /// Parent column ordinal in that input.
    column: ColumnNumber,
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

/// Constructed preparation sub-service owning `PatternCompiler`, `ExactAnalyzer`, and `Description`.
#[derive(Debug)]
pub(crate) struct WitnessCompiler<C, Cat, Desc, Op> {
    /// Owned pattern compiler and shared pattern memo.
    patterns: PatternCompiler<C>,
    /// Owned catalog-backed provenance analyzer.
    exact: ExactAnalyzer<Cat, Op>,
    /// Owned relation description lookup.
    description: Desc,
}

impl<C, Cat, Desc, Op> WitnessCompiler<C, Cat, Desc, Op>
where
    C: Compare,
    Cat: Catalog,
    Desc: Description,
    Op: OperatorCatalog,
{
    /// Constructs a witness compiler owning its injected preparation collaborators.
    #[must_use = "Store WitnessCompiler inside ScreenService to prepare witness programs and clauses."]
    pub(crate) fn new(compare: C, catalog: Cat, description: Desc, operators: Op) -> Self {
        Self {
            patterns: PatternCompiler::new(compare),
            exact: ExactAnalyzer::new(catalog, operators),
            description,
        }
    }

    /// Reports whether `relation` is a file-scoped provider-filled relation to ask before checks.
    #[must_use = "Include eligible provider-filled relations in asked_first."]
    pub(crate) fn is_provider_filled_for_file(&self, relation: Relation) -> Presence {
        if self.exact.scope_of(relation) == RowScope::File
            && self.description.class_of(relation) != Class::Engine
            && matches!(self.exact.fact_form(relation), FactForm::Filled { .. })
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Derives and caches unbound prerequisite clauses for all admitted bindings.
    #[must_use = "Pass the derived requirements into bind_clause_atoms to build the ClauseTable."]
    pub(crate) fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        self.exact
            .derive_binding_requirements(programs, requirements, bound, admitted, target)
    }

    /// Builds the [`WitnessFact`] descriptor for `relation` using owned catalog and description collaborators.
    fn build_fact_entry(&self, relation: Relation, offer: Option<TargetOffer>) -> WitnessFact {
        let scope = self.exact.scope_of(relation);
        let family = if scope == RowScope::Project {
            WitnessFamily::Project
        } else if self.description.class_of(relation) == Class::Engine {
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
        let form = self.exact.fact_form(relation);
        let key_column = self.exact.key_column_for(relation, form);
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
        let compiled = self.patterns.compile(key);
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
        shape: &ryo_table::Shape,
    ) -> NodeWitness {
        let expands = input
            .target
            .offers
            .get(&tree.relation)
            .map_or(Expansions::Included, |item| item.expands);
        let own_tree = self.exact.covers_own_tree(tree.relation, expands) == TreeCoverage::OwnTree;
        let (domain, domain_column, edge_columns) =
            match (self.exact.tree_reading(tree.relation), tree.form) {
                (TreeReading::Edges, _) | (_, TreeForm::Edges) => {
                    let has_parent = add_domain_inst(&mut state.program, ScreenDomain::HasParent);
                    let parents =
                        add_domain_inst(&mut state.program, ScreenDomain::Parents(has_parent));
                    let _children =
                        add_domain_inst(&mut state.program, ScreenDomain::Children(parents));
                    let parent_col = logical_tree_column(tree.columns, ColumnNumber::from(0_u32));
                    let child_col = logical_tree_column(tree.columns, ColumnNumber::from(1_u32));
                    let edges = if own_tree {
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
                        add_domain_inst(
                            &mut state.program,
                            ScreenDomain::Fact { slot, filter: None },
                        ),
                        key_col,
                        None,
                    )
                }
            };
        let need = add_need_inst(&mut state.program, ScreenNeed::Some(domain));
        let exact = if own_tree {
            base_exact_row(tree.source, shape, domain, &state.program)
        } else {
            None
        };
        NodeWitness {
            domain,
            domain_column,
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
        shape: &ryo_table::Shape,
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
                        edge_columns: None,
                        need: NEED_EMPTY,
                        exact: None,
                        fact_slot: Some(slot),
                    };
                }
                let key_column = fact.and_then(|item| item.key_column);
                let domain = if key_column.is_some() {
                    add_domain_inst(
                        &mut state.program,
                        ScreenDomain::Fact { slot, filter: None },
                    )
                } else {
                    DOMAIN_ANY
                };
                let need = add_need_inst(&mut state.program, ScreenNeed::RowExists(slot));
                let exact = base_exact_row(source, shape, domain, &state.program);
                NodeWitness {
                    domain,
                    domain_column: key_column,
                    edge_columns: None,
                    need,
                    exact,
                    fact_slot: Some(slot),
                }
            }
            BoundSource::Other => NodeWitness {
                domain: DOMAIN_ANY,
                domain_column: None,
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
            .exact
            .input_column_kind(input.plan, source, test.column);
        let provenance = self.exact.trace_column_provenance(
            input.plan,
            node,
            test.input,
            test.column,
            &input.target.offers,
        );
        let alignment = self.exact.domain_column_alignment(
            input.plan,
            node,
            test.input,
            test.column,
            input_witness.domain_column,
            &input.target.offers,
        );
        let meta = StepColumnMeta {
            col_kind,
            provenance,
            alignment,
            fact_slot: input_witness.fact_slot,
        };
        let symbols = ryo_programs::symbols(input.loaded);
        if let Some(validity) =
            apply_exact_literal_test(&mut state.program, input.target, test, symbols, meta, gate)
        {
            return validity;
        }
        let Some(pattern_key) = build_pattern_key(test, symbols) else {
            return PatternValidity::Refused;
        };
        let can_attach = col_kind == Some(CellKind::File)
            || provenance == ColumnProvenance::SourceText
            || (col_kind == Some(CellKind::Symbol)
                && matches!(
                    provenance,
                    ColumnProvenance::FactColumn { relation, .. }
                        if input_witness.fact_slot.is_some()
                            && state.fact_by_relation.get(&relation) == input_witness.fact_slot.as_ref()
                ));
        if !can_attach {
            return PatternValidity::Refused;
        }
        let pat_slot = self.add_pattern(state, &pattern_key);
        if state
            .program
            .patterns
            .get(pat_slot.0)
            .map_or(PatternValidity::Refused, pattern_validity)
            == PatternValidity::Refused
        {
            let invalid = add_need_inst(&mut state.program, ScreenNeed::InvalidPattern(pat_slot));
            gate.need = add_need_inst(
                &mut state.program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: invalid,
                },
            );
            return PatternValidity::Refused;
        }
        if col_kind == Some(CellKind::File) {
            let path_need = add_need_inst(
                &mut state.program,
                ScreenNeed::PathMatches {
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            );
            gate.need = add_need_inst(
                &mut state.program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: path_need,
                },
            );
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
        plan: &ryo_operators::PreparedProgram,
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
            if let Some(col_info) = self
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

    /// Attaches one scalar (`Number` or `Flag`) fact filter for `resolved` onto `join_state`.
    fn attach_fact_scalar(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        resolved: ResolvedSelectCol,
        test: FactScalarTest,
        join_state: &mut JoinPropagateState<'_>,
    ) {
        let provenance = self.exact.trace_column_provenance(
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
        let scalar_need = add_need_inst(
            &mut state.program,
            ScreenNeed::FactColumnScalar { slot, column, test },
        );
        *join_state.need = add_need_inst(
            &mut state.program,
            ScreenNeed::Both {
                left: *join_state.need,
                right: scalar_need,
            },
        );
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
            let scalar_dom = add_domain_inst(
                &mut state.program,
                ScreenDomain::FactScalar { slot, column, test },
            );
            *dom_slot = add_domain_inst(
                &mut state.program,
                ScreenDomain::Both {
                    left: *dom_slot,
                    right: scalar_dom,
                },
            );
        }
    }

    /// Applies one `PlanExpression::Compare` conjunct inside a `Select` condition.
    fn apply_select_compare(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        cmp: &ryo_operators::RowComparison,
        join_state: &mut JoinPropagateState<'_>,
    ) {
        if let Some(num_cmp) = extract_number_comparison(cmp.comparator, &cmp.left, &cmp.right)
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, num_cmp.column)
            && resolved.kind == CellKind::Number
        {
            self.attach_fact_scalar(
                state,
                input,
                cx,
                resolved,
                FactScalarTest::Number {
                    comparator: num_cmp.comparator,
                    value: num_cmp.value,
                },
                join_state,
            );
        } else if let Some(flag_cmp) =
            extract_flag_comparison(cmp.comparator, &cmp.left, &cmp.right)
            && let Some(resolved) =
                self.resolve_select_col(input.plan, cx.select, cx.sources, flag_cmp.column)
            && resolved.kind == CellKind::Flag
        {
            self.attach_fact_scalar(
                state,
                input,
                cx,
                resolved,
                FactScalarTest::Flag(flag_cmp.target),
                join_state,
            );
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
            && lhs.kind == CellKind::Node
            && rhs.kind == CellKind::Node
        {
            propagate_join_equality(&mut state.program, cx, lhs, rhs, join_state);
        } else {
            // Other binary comparisons do not narrow scalar or node-join witnesses.
        }
    }

    /// Applies one `PlanExpression::In` numeric membership conjunct inside a `Select` condition.
    fn apply_select_in(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        pair: &ryo_operators::ExpressionPair,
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
        let provenance = self.exact.trace_column_provenance(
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
            let term = add_need_inst(
                &mut state.program,
                ScreenNeed::FactColumnScalar {
                    slot,
                    column,
                    test: FactScalarTest::Number {
                        comparator: Comparator::Equal,
                        value,
                    },
                },
            );
            any_need = add_need_inst(
                &mut state.program,
                ScreenNeed::Either {
                    left: any_need,
                    right: term,
                },
            );
        }
        *join_state.need = add_need_inst(
            &mut state.program,
            ScreenNeed::Both {
                left: *join_state.need,
                right: any_need,
            },
        );
    }

    /// Applies `Select` condition numeric/flag fact filters and 2-source node/edge join domain propagation.
    fn apply_select_condition(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        cx: SelectCompileCtx<'_>,
        input_domains: &mut [DomainId],
        need: &mut NeedId,
    ) -> Option<JoinDomainResult> {
        let RowCondition::Tested(cond) = &cx.select.condition else {
            return None;
        };
        let mut conjuncts = Vec::new();
        flatten_conjuncts(
            ryo_operators::compare::service::expression(cond),
            &mut conjuncts,
        );
        let mut join_state = JoinPropagateState {
            input_domains,
            need,
            edge_parent_dom: None,
            join_narrowed: Presence::Absent,
        };

        for expr in conjuncts {
            match expr {
                PlanExpression::Compare(cmp) => {
                    self.apply_select_compare(state, input, cx, cmp, &mut join_state);
                }
                PlanExpression::In(pair) => {
                    self.apply_select_in(state, input, cx, pair, &mut join_state);
                }
                PlanExpression::Column(col_ref) => {
                    if let Some(resolved) =
                        self.resolve_select_col(input.plan, cx.select, cx.sources, col_ref)
                        && resolved.kind == CellKind::Flag
                    {
                        self.attach_fact_scalar(
                            state,
                            input,
                            cx,
                            resolved,
                            FactScalarTest::Flag(FlagTarget::True),
                            &mut join_state,
                        );
                    }
                }
                PlanExpression::And(_)
                | PlanExpression::Call(_)
                | PlanExpression::List(_)
                | PlanExpression::Literal(_)
                | PlanExpression::Not(_)
                | PlanExpression::NotIn(_)
                | PlanExpression::Number(_)
                | PlanExpression::Or(_) => {}
            }
        }
        if join_state.join_narrowed == Presence::Absent {
            return None;
        }
        select_output_join_domain(cx, join_state.input_domains, join_state.edge_parent_dom)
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
        let sources = ryo_operators::prepare::service::sources(input.plan, node);
        let summary = ryo_operators::prepare::service::summary(input.plan, node);
        let symbols = ryo_programs::symbols(input.loaded);
        let mut exact_valid = PatternValidity::Valid;
        for pass in [Presence::Present, Presence::Absent] {
            for test in &summary.tests {
                let is_exact_lit = if exact_literal_globs(test, symbols).is_some() {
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
                        let some_dom =
                            add_need_inst(&mut state.program, ScreenNeed::Some(local_gate.domain));
                        *gate_need = add_need_inst(
                            &mut state.program,
                            ScreenNeed::Both {
                                left: *gate_need,
                                right: some_dom,
                            },
                        );
                    }
                } else {
                    exact_valid = PatternValidity::Refused;
                }
            }
        }
        exact_valid
    }

    /// Propagates the optional [`ExactRowState`] across `node` when all step tests are exact-valid.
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
        let sources = ryo_operators::prepare::service::sources(input.plan, node);
        let summary = ryo_operators::prepare::service::summary(input.plan, node);
        if sources.len() == 1_usize
            && summary.tests.is_empty()
            && sources
                .first()
                .is_some_and(|src| !matches!(src, BoundSource::Node(_)))
        {
            return compiled_inputs.first()?.exact.clone();
        }
        let input_exact: Vec<Option<ExactRowState>> = compiled_inputs
            .iter()
            .map(|item| item.exact.clone())
            .collect();
        self.exact
            .propagate_exact_row(input.plan, node, domain, &input_exact)
    }

    /// Compiles one `PlanNodeId` in the merged `PreparedProgram` bottom-up.
    pub(crate) fn compile_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
    ) -> NodeWitness {
        if let Some(cached) = state.nodes.get(&node) {
            return cached.clone();
        }
        let shape = ryo_operators::prepare::service::shape(input.plan, node);
        let sources = ryo_operators::prepare::service::sources(input.plan, node);
        let summary = ryo_operators::prepare::service::summary(input.plan, node);
        let call = ryo_operators::prepare::service::call(input.plan, node);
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
        // ignore: idiomatic.arch/operator-meaning-once - Witness compiler inspects SelectArguments conditions for screen-only sound overapproximation without evaluating operator rows.
        if let OperatorCall::Select(select) = call {
            let select_out = self.apply_select_condition(
                state,
                input,
                SelectCompileCtx {
                    node,
                    select,
                    sources,
                    compiled_inputs: &compiled_inputs,
                    summary_columns: &summary.columns,
                    all_of: if matches!(summary.gate, Gate::AllOf(_)) {
                        Presence::Present
                    } else {
                        Presence::Absent
                    },
                },
                &mut input_domains,
                &mut need,
            );
            if sources.len() == 1_usize
                && let Some(&updated_dom) = input_domains.first()
            {
                dom_state.domain = updated_dom;
            } else if let Some(JoinDomainResult {
                domain: joined_dom,
                column: joined_col,
            }) = select_out
            {
                dom_state.domain = joined_dom;
                dom_state.domain_column = joined_col;
                dom_state.edge_columns = None;
            } else {
                // Multi-source Select without a narrowed join domain keeps gate.domain.
            }
        }
        if dom_state.domain != DOMAIN_ANY {
            let some_dom = add_need_inst(&mut state.program, ScreenNeed::Some(dom_state.domain));
            need = add_need_inst(
                &mut state.program,
                ScreenNeed::Both {
                    left: need,
                    right: some_dom,
                },
            );
        }
        let fact_slot = if compiled_inputs.len() == 1_usize {
            compiled_inputs.first().and_then(|item| item.fact_slot)
        } else {
            None
        };
        let exact =
            self.propagate_node_exact(input, node, dom_state.domain, &compiled_inputs, exact_valid);
        let witness = NodeWitness {
            domain: dom_state.domain,
            domain_column: dom_state.domain_column,
            edge_columns: dom_state.edge_columns,
            need,
            exact,
            fact_slot,
        };
        let _old = state.nodes.insert(node, witness.clone());
        witness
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
        keys: &[ryo_programs::BoundKey],
    ) -> Option<NeedId> {
        let cross_summary = ryo_operators::prepare::service::summary(input.plan, cross_node);
        let cross_shape = ryo_operators::prepare::service::shape(input.plan, cross_node);
        let cross_cols = ryo_table::table::service::columns(cross_shape);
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
            let provenance = self.exact.trace_column_provenance(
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
            let f_dom = add_domain_inst(
                &mut state.program,
                ScreenDomain::Fact {
                    slot: fact_slot,
                    filter: Some(filter),
                },
            );
            let f_need = add_need_inst(&mut state.program, ScreenNeed::Some(f_dom));
            keys_need = add_need_inst(
                &mut state.program,
                ScreenNeed::Either {
                    left: keys_need,
                    right: f_need,
                },
            );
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
        let bound_crossings = ryo_programs::crossings(bound, entry.binding);
        let mut roots = Vec::with_capacity(split.crossing.len());
        let mut domain_roots = Vec::new();
        for (cross_idx, crossing) in split.crossing.iter().enumerate() {
            let cross_node = ryo_programs::node(bound, entry.binding, crossing.step);
            let mut witness = self.compile_node(state, input, cross_node);
            if let Some(bound_cross) = bound_crossings.get(cross_idx)
                && !bound_cross.keys.is_empty()
                && let Some(fact_slot) = witness.fact_slot
                && let Some(keys_need) =
                    self.crossing_keys_need(state, input, cross_node, fact_slot, &bound_cross.keys)
            {
                witness.need = add_need_inst(
                    &mut state.program,
                    ScreenNeed::Both {
                        left: witness.need,
                        right: keys_need,
                    },
                );
            }
            let root_idx = RootIndex(state.program.roots.len());
            state.program.roots.push(witness.need);
            roots.push(root_idx);
            let domain_step = single_domain_step(&crossing.bound).or(match crossing.bound {
                CrossingBound::BelowAncestorDomain(step) => Some(step),
                CrossingBound::All
                | CrossingBound::KeyedBy { .. }
                | CrossingBound::Reachable(_) => None,
            });
            if let Some(domain_step) = domain_step {
                let dom_node = ryo_programs::node(bound, entry.binding, domain_step);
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
        let Ok(reads) = ryo_programs::reads(bound, entry.binding) else {
            return;
        };
        let filled_reads: Box<[Relation]> = reads.filled.iter().map(|item| item.relation).collect();
        let has_late_reads = if !reads.declared.is_empty() || !reads.hosted.is_empty() {
            Presence::Present
        } else {
            Presence::Absent
        };
        match ryo_programs::bound_cut(bound, entry.binding) {
            RuleCut::FileLocal => {
                let emit = ryo_programs::bound_emit(bound, entry.binding);
                let witness = self.compile_node(state, input, emit.node);
                let root_idx = RootIndex(state.program.roots.len());
                state.program.roots.push(witness.need);
                if let Some(exact_row) = &witness.exact
                    && let Some(cert) = build_certificate(&state.program, root_idx, exact_row)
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

    /// Compiles all admitted bindings into a [`WitnessProgram`] seeded with `scope_tag`.
    #[must_use = "Arrange, finalize certificates, and store the compiled WitnessProgram in Screens."]
    pub(crate) fn compile_witness_roots(
        &self,
        programs: &Programs,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
        target: &CompileTarget,
        scope_tag: ScopeTag,
    ) -> WitnessProgram {
        let input = CompileInput {
            loaded: programs,
            plan: ryo_programs::bound_plan(bound),
            target,
        };
        let mut state = CompileState::with_scope(scope_tag);
        for &entry in admitted {
            self.compile_binding(&mut state, input, bound, entry);
        }
        state.program
    }

    /// Collects the ordered set of provider-filled file relations referenced by `program`.
    #[must_use = "Store the asked_first relations on Screens for pre-checks provider filling."]
    pub(crate) fn collect_asked_first(&self, program: &WitnessProgram) -> Box<[Relation]> {
        let mut asked_first = BTreeSet::new();
        for fact in &program.facts {
            if fact.available == FactAvailability::Available
                && self.is_provider_filled_for_file(fact.relation) == Presence::Present
            {
                let _inserted = asked_first.insert(fact.relation);
            }
        }
        asked_first.into_iter().collect()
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
    summary: &ryo_operators::StepSummary,
    compiled_inputs: &[NodeWitness],
    input_domains: &[DomainId],
    gate_domain: DomainId,
) -> NodeDomainState {
    if let (Some(&only_dom), Some(only_w)) = (input_domains.first(), compiled_inputs.first())
        && compiled_inputs.len() == 1_usize
    {
        NodeDomainState {
            domain: only_dom,
            domain_column: map_input_column(
                &summary.columns,
                InputNumber::from(0_usize),
                only_w.domain_column,
            ),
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
        NodeDomainState {
            domain: dom,
            domain_column: map_input_column(&summary.columns, *single_in, inp_w.domain_column),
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
            edge_columns: None,
        }
    } else {
        NodeDomainState {
            domain: gate_domain,
            domain_column: None,
            edge_columns: None,
        }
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

/// Flattens top-level `PlanExpression::And` conjuncts into `out`.
fn flatten_conjuncts<'a>(expr: &'a PlanExpression, out: &mut Vec<&'a PlanExpression>) {
    match expr {
        PlanExpression::And(pair) => {
            flatten_conjuncts(&pair.left, out);
            flatten_conjuncts(&pair.right, out);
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
        | PlanExpression::Or(_) => out.push(expr),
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
        add_domain_inst(program, ScreenDomain::Children(join.node_dom))
    };
    let child_dom = add_domain_inst(
        program,
        ScreenDomain::Both {
            left: join.edge_dom,
            right: children_of_node,
        },
    );
    let parents_of_edge = if join.edge_dom == DOMAIN_ANY {
        DOMAIN_ANY
    } else {
        add_domain_inst(program, ScreenDomain::Parents(join.edge_dom))
    };
    let parent_dom = add_domain_inst(
        program,
        ScreenDomain::Both {
            left: join.node_dom,
            right: parents_of_edge,
        },
    );
    if let Some(slot) = acc.input_domains.get_mut(usize::from(join.edge_in)) {
        *slot = child_dom;
    }
    if let Some(slot) = acc.input_domains.get_mut(usize::from(join.node_in)) {
        *slot = parent_dom;
    }
    acc.edge_parent_dom = Some(EdgeParentDomain {
        input: join.edge_in,
        column: join.edges.parent,
        domain: parent_dom,
    });
    if child_dom != DOMAIN_ANY {
        let some = add_need_inst(program, ScreenNeed::Some(child_dom));
        *acc.need = add_need_inst(
            program,
            ScreenNeed::Both {
                left: *acc.need,
                right: some,
            },
        );
        acc.join_narrowed = Presence::Present;
    }
    if parent_dom != DOMAIN_ANY {
        let some = add_need_inst(program, ScreenNeed::Some(parent_dom));
        *acc.need = add_need_inst(
            program,
            ScreenNeed::Both {
                left: *acc.need,
                right: some,
            },
        );
        acc.join_narrowed = Presence::Present;
    }
}

/// Propagates one node-equality conjunct across a 2-source `Select`, intersecting matching node
/// domains or traversing own-tree `syntax-child` parent/child edges.
fn propagate_join_equality(
    program: &mut WitnessProgram,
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
    let (Some(&dom_l), Some(&dom_r)) = (
        acc.input_domains.get(lhs_idx),
        acc.input_domains.get(rhs_idx),
    ) else {
        return;
    };
    // Case 1: Both sides equate their primary node-domain column (`l.id = r.id`).
    if w_l.domain_column == Some(lhs.column) && w_r.domain_column == Some(rhs.column) {
        let joined = add_domain_inst(
            program,
            ScreenDomain::Both {
                left: dom_l,
                right: dom_r,
            },
        );
        if let Some(slot) = acc.input_domains.get_mut(lhs_idx) {
            *slot = joined;
        }
        if let Some(slot) = acc.input_domains.get_mut(rhs_idx) {
            *slot = joined;
        }
        if joined != DOMAIN_ANY {
            let some = add_need_inst(program, ScreenNeed::Some(joined));
            *acc.need = add_need_inst(
                program,
                ScreenNeed::Both {
                    left: *acc.need,
                    right: some,
                },
            );
            acc.join_narrowed = Presence::Present;
        }
        if let Some(edges) = w_l.edge_columns
            && edges.child == lhs.column
            && joined != DOMAIN_ANY
        {
            let parent_dom = add_domain_inst(program, ScreenDomain::Parents(joined));
            acc.edge_parent_dom = Some(EdgeParentDomain {
                input: lhs.input,
                column: edges.parent,
                domain: parent_dom,
            });
        } else if let Some(edges) = w_r.edge_columns
            && edges.child == rhs.column
            && joined != DOMAIN_ANY
        {
            let parent_dom = add_domain_inst(program, ScreenDomain::Parents(joined));
            acc.edge_parent_dom = Some(EdgeParentDomain {
                input: rhs.input,
                column: edges.parent,
                domain: parent_dom,
            });
        } else {
            // Neither side is an own-tree edge joined on its child column.
        }
        return;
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
    }
}

/// Chooses the narrowest surviving output [`JoinDomainResult`] from a 2-source `Select` join.
fn select_output_join_domain(
    cx: SelectCompileCtx<'_>,
    input_domains: &[DomainId],
    edge_parent_dom: Option<EdgeParentDomain>,
) -> Option<JoinDomainResult> {
    for (out_idx, origin) in cx.summary_columns.iter().enumerate() {
        let ColumnOrigin::Input { input, column } = *origin else {
            continue;
        };
        let out_col = col_from_index(Count::from(out_idx));
        if let Some(ep) = edge_parent_dom
            && ep.input == input
            && ep.column == column
            && ep.domain != DOMAIN_ANY
        {
            return Some(JoinDomainResult {
                domain: ep.domain,
                column: out_col,
            });
        }
        let src_idx = usize::from(input);
        if let (Some(w), Some(&dom)) = (cx.compiled_inputs.get(src_idx), input_domains.get(src_idx))
            && w.domain_column == Some(column)
            && dom != DOMAIN_ANY
        {
            return Some(JoinDomainResult {
                domain: dom,
                column: out_col,
            });
        }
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
            gate.domain = add_domain_inst(
                program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: test_dom,
                },
            );
            PatternValidity::Valid
        }
        DomainColumnAlignment::EdgeParent if allow_edge_parent == Presence::Present => {
            let some_dom = add_need_inst(program, ScreenNeed::Some(test_dom));
            gate.need = add_need_inst(
                program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: some_dom,
                },
            );
            let parent_dom = if test_dom == DOMAIN_EMPTY {
                DOMAIN_EMPTY
            } else {
                add_domain_inst(program, ScreenDomain::Parents(test_dom))
            };
            gate.domain = add_domain_inst(
                program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: parent_dom,
                },
            );
            PatternValidity::Refused
        }
        DomainColumnAlignment::EdgeParent | DomainColumnAlignment::Different => {
            let some_dom = add_need_inst(program, ScreenNeed::Some(test_dom));
            gate.need = add_need_inst(
                program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: some_dom,
                },
            );
            PatternValidity::Refused
        }
    }
}

/// Applies a wildcard-free kind, field, or source-text `GlobAny` test onto `gate`, intersecting
/// into `gate.domain` only when `meta.alignment` proves the tested column and `domain_column`
/// track the same node position (or parent/child of the same own-tree edge).
fn apply_exact_literal_test(
    program: &mut WitnessProgram,
    target: &CompileTarget,
    test: &StepTest,
    symbols: &FrozenDictionary,
    meta: StepColumnMeta,
    gate: &mut GateWitness,
) -> Option<PatternValidity> {
    match meta.provenance {
        ColumnProvenance::SyntaxKind => {
            if target.kinds.is_empty() {
                return Some(PatternValidity::Refused);
            }
            let Some(literals) = exact_literal_globs(test, symbols) else {
                return Some(PatternValidity::Refused);
            };
            let mut kind_dom = DOMAIN_EMPTY;
            for literal in literals {
                if let Some(&kind_bits) = target.kinds.get(&literal) {
                    let one = add_domain_inst(program, ScreenDomain::Kind(kind_bits));
                    kind_dom = add_domain_inst(
                        program,
                        ScreenDomain::Either {
                            left: kind_dom,
                            right: one,
                        },
                    );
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
            let Some(literals) = exact_literal_globs(test, symbols) else {
                return Some(PatternValidity::Refused);
            };
            if literals.iter().any(|lit| lit.0.is_empty()) {
                return Some(PatternValidity::Refused);
            }
            let mut field_dom = DOMAIN_EMPTY;
            for literal in literals {
                if let Some(&field_code) = target.fields.get(&literal)
                    && field_code != FieldCode::from(0_u16)
                {
                    let one = add_domain_inst(program, ScreenDomain::Field(field_code));
                    field_dom = add_domain_inst(
                        program,
                        ScreenDomain::Either {
                            left: field_dom,
                            right: one,
                        },
                    );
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
            let literals = exact_literal_globs(test, symbols)?;
            let mut text_dom = DOMAIN_EMPTY;
            for literal in literals {
                let one = add_domain_inst(program, ScreenDomain::Text(literal));
                text_dom = add_domain_inst(
                    program,
                    ScreenDomain::Either {
                        left: text_dom,
                        right: one,
                    },
                );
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
            Some(ScreenDomain::Parents(inner) | ScreenDomain::Children(inner)) => {
                stack.push(*inner);
            }
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Field(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::TextMatching { .. },
            )
            | None => {}
        }
    }
    Presence::Present
}

/// Attaches a compiled non-path pattern onto `(domain, need)` according to column provenance.
fn attach_pattern(
    program: &mut WitnessProgram,
    pat_slot: PatternSlot,
    meta: StepColumnMeta,
    gate: &mut GateWitness,
    exact_valid: &mut PatternValidity,
) {
    if let ColumnProvenance::FactColumn { column, .. } = meta.provenance
        && let Some(slot) = meta.fact_slot
    {
        let m_need = add_need_inst(
            program,
            ScreenNeed::FactColumnMatches {
                slot,
                column,
                pattern: pat_slot,
                polarity: Polarity::Positive,
            },
        );
        gate.need = add_need_inst(
            program,
            ScreenNeed::Both {
                left: gate.need,
                right: m_need,
            },
        );
        let m_dom = add_domain_inst(
            program,
            ScreenDomain::FactMatching {
                slot,
                column,
                pattern: pat_slot,
                polarity: Polarity::Positive,
            },
        );
        gate.domain = add_domain_inst(
            program,
            ScreenDomain::Both {
                left: gate.domain,
                right: m_dom,
            },
        );
    } else if meta.provenance == ColumnProvenance::SourceText {
        let narrowed_syntax_domain = meta.alignment == DomainColumnAlignment::SameNode
            && gate.domain != DOMAIN_ANY
            && is_syntax_only_domain(program, gate.domain) == Presence::Present;
        if !narrowed_syntax_domain {
            let m_need = add_need_inst(
                program,
                ScreenNeed::SyntaxMatches {
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            );
            gate.need = add_need_inst(
                program,
                ScreenNeed::Both {
                    left: gate.need,
                    right: m_need,
                },
            );
        }
        if meta.alignment == DomainColumnAlignment::SameNode {
            let m_dom = add_domain_inst(
                program,
                ScreenDomain::TextMatching {
                    pattern: pat_slot,
                    polarity: Polarity::Positive,
                },
            );
            gate.domain = add_domain_inst(
                program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: m_dom,
                },
            );
        } else {
            *exact_valid = PatternValidity::Refused;
        }
    } else {
        *exact_valid = PatternValidity::Refused;
    }
}
