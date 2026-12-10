// ignore: idiomatic.arch/file-length - Cohesive witness compiler combining WitnessProgram operations, algebra simplification, node compilation, and root preparation under one WitnessCompiler impl.
//! Step-level witness compiler, inherent `WitnessProgram` operations, and root compilation.

use super::types::{
    BindingWitnessPlan, CompileInput, CompileState, CompileTarget, CrossingDomainRoot, DOMAIN_ANY,
    DOMAIN_EMPTY, DomainId, ExactEligibility, ExactRowState, FactAvailability, FactColumnFilter,
    FactSlot, GateWitness, NEED_ANY, NEED_EMPTY, NeedId, NodeWitness, PatternSlot, Polarity,
    RootIndex, ScopeTag, ScreenDomain, ScreenNeed, SyntaxOnlyFlag, TargetOffer, WitnessFact,
    WitnessProgram,
};
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compact::service::compact_and_optimize;
use crate::screen::concepts::cost::service::schedule_program;
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::service::{ExactAnalyzer, base_exact_row, build_certificate};
use crate::screen::concepts::exact::types::ColumnProvenance;
use crate::screen::concepts::patterns::service::{PatternCompiler, pattern_validity};
use crate::screen::concepts::patterns::types::{PatternKey, PatternText, PatternValidity};
use crate::screen::concepts::roots::service::{AdmittedBinding, single_domain_step};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::FxHashMap;
use ryo_operators::{
    BoundSource, Compare, Function, Gate, InputNumber, LiteralText, OperatorCatalog, PlanNodeId,
    StepTest, TreeForm,
};
use ryo_plan::{Cut, RuleCut};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{
    Catalog, Class, Description, Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage,
    TreeReading,
};
use ryo_symbols::{FrozenDictionary, Lookup as _};
use ryo_table::{CellKind, Count};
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
                Some(ScreenDomain::Fact { slot, .. } | ScreenDomain::FactMatching { slot, .. }) => {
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
        | Function::Camel
        | Function::Concat
        | Function::FloatTextGreaterOrEqual
        | Function::IntegerSuccessor
        | Function::Kebab
        | Function::Lower
        | Function::NaturalLess
        | Function::NumericGreaterOrEqual
        | Function::Pascal
        | Function::Snake => None,
    }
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

    /// Compiles and records a pattern in `state.program`.
    fn add_pattern(&self, state: &mut CompileState, key: &PatternKey) -> PatternSlot {
        let compiled = self.patterns.compile(key);
        let prog = &mut state.program;
        let slot = PatternSlot(prog.patterns.len());
        prog.patterns.push(compiled);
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
            BoundSource::Tree { relation, form, .. } => {
                let expands = input
                    .target
                    .offers
                    .get(relation)
                    .map_or(Expansions::Included, |item| item.expands);
                let own_tree =
                    self.exact.covers_own_tree(*relation, expands) == TreeCoverage::OwnTree;
                let domain = match (self.exact.tree_reading(*relation), form) {
                    (TreeReading::Edges, _) | (_, TreeForm::Edges) => {
                        let has_parent =
                            add_domain_inst(&mut state.program, ScreenDomain::HasParent);
                        let parents =
                            add_domain_inst(&mut state.program, ScreenDomain::Parents(has_parent));
                        let _children =
                            add_domain_inst(&mut state.program, ScreenDomain::Children(parents));
                        has_parent
                    }
                    (TreeReading::Nodes | TreeReading::Places, _)
                    | (_, TreeForm::Elements | TreeForm::Places) => DOMAIN_ANY,
                    (TreeReading::TokenLinks | TreeReading::Filled, TreeForm::TokenLinks) => {
                        let slot = self.fact_slot(state, input.target, *relation);
                        add_domain_inst(
                            &mut state.program,
                            ScreenDomain::Fact { slot, filter: None },
                        )
                    }
                };
                let need = add_need_inst(&mut state.program, ScreenNeed::Some(domain));
                let exact = if own_tree {
                    base_exact_row(source, shape, domain, &state.program)
                } else {
                    None
                };
                NodeWitness {
                    domain,
                    need,
                    exact,
                    fact_slot: None,
                }
            }
            BoundSource::Catalog { relation, .. } => {
                let slot = self.fact_slot(state, input.target, *relation);
                let fact = state.program.facts.get(slot.0);
                if fact.is_some_and(|item| {
                    item.available == FactAvailability::Unavailable
                        && item.absent == Presence::Absent
                }) {
                    return NodeWitness {
                        domain: DOMAIN_EMPTY,
                        need: NEED_EMPTY,
                        exact: None,
                        fact_slot: Some(slot),
                    };
                }
                let domain = if fact.is_some_and(|item| item.key_column.is_some()) {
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
                    need,
                    exact,
                    fact_slot: Some(slot),
                }
            }
            BoundSource::Other => NodeWitness {
                domain: DOMAIN_ANY,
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
        let symbols = ryo_programs::symbols(input.loaded);
        if let Some(validity) = apply_exact_literal_test(
            &mut state.program,
            input.target,
            test,
            symbols,
            col_kind,
            provenance,
            gate,
        ) {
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
            attach_pattern(
                &mut state.program,
                pat_slot,
                provenance,
                input_witness.fact_slot,
                gate,
                &mut exact_valid,
            );
            exact_valid
        }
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
        let mut exact_valid = PatternValidity::Valid;
        for test in &summary.tests {
            if let (Some(src), Some(input_w)) = (
                sources.get(usize::from(test.input)),
                compiled_inputs.get(usize::from(test.input)),
            ) {
                let target_test = StepTestTarget {
                    node,
                    test,
                    source: src,
                    witness: input_w,
                };
                if self.apply_step_test(state, input, target_test, &mut gate)
                    == PatternValidity::Refused
                {
                    exact_valid = PatternValidity::Refused;
                }
            } else {
                exact_valid = PatternValidity::Refused;
            }
        }
        let GateWitness { domain, mut need } = gate;
        if domain != DOMAIN_ANY {
            let some_dom = add_need_inst(&mut state.program, ScreenNeed::Some(domain));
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
        let input_exact: Vec<Option<ExactRowState>> = compiled_inputs
            .iter()
            .map(|item| item.exact.clone())
            .collect();
        let exact = if exact_valid == PatternValidity::Valid {
            if sources.len() == 1_usize
                && summary.tests.is_empty()
                && sources
                    .first()
                    .is_some_and(|src| !matches!(src, BoundSource::Node(_)))
            {
                compiled_inputs.first().and_then(|item| item.exact.clone())
            } else {
                self.exact
                    .propagate_exact_row(input.plan, node, domain, &input_exact)
            }
        } else {
            None
        };
        let witness = NodeWitness {
            domain,
            need,
            exact,
            fact_slot,
        };
        let _old = state.nodes.insert(node, witness.clone());
        witness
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
                && let Some(fact_slot) = witness.fact_slot
            {
                for key in &bound_cross.keys {
                    let f_dom = add_domain_inst(
                        &mut state.program,
                        ScreenDomain::Fact {
                            slot: fact_slot,
                            filter: Some(FactColumnFilter {
                                column: key.column,
                                literals: vec![key.word].into_boxed_slice(),
                            }),
                        },
                    );
                    let f_need = add_need_inst(&mut state.program, ScreenNeed::Some(f_dom));
                    witness.need = add_need_inst(
                        &mut state.program,
                        ScreenNeed::Both {
                            left: witness.need,
                            right: f_need,
                        },
                    );
                }
            }
            let root_idx = RootIndex(state.program.roots.len());
            state.program.roots.push(witness.need);
            roots.push(root_idx);
            if let Some(domain_step) = single_domain_step(&crossing.bound) {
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

/// Applies a wildcard-free kind, field, or source-text `GlobAny` test directly onto `gate.domain`.
fn apply_exact_literal_test(
    program: &mut WitnessProgram,
    target: &CompileTarget,
    test: &StepTest,
    symbols: &FrozenDictionary,
    col_kind: Option<CellKind>,
    provenance: ColumnProvenance,
    gate: &mut GateWitness,
) -> Option<PatternValidity> {
    match provenance {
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
            gate.domain = add_domain_inst(
                program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: kind_dom,
                },
            );
            Some(PatternValidity::Valid)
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
            gate.domain = add_domain_inst(
                program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: field_dom,
                },
            );
            Some(PatternValidity::Valid)
        }
        ColumnProvenance::SourceText if col_kind != Some(CellKind::File) => {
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
            gate.domain = add_domain_inst(
                program,
                ScreenDomain::Both {
                    left: gate.domain,
                    right: text_dom,
                },
            );
            Some(PatternValidity::Valid)
        }
        ColumnProvenance::SourceText
        | ColumnProvenance::FactColumn { .. }
        | ColumnProvenance::Other => None,
    }
}

/// Attaches a compiled non-path pattern onto `(domain, need)` according to column provenance.
fn attach_pattern(
    program: &mut WitnessProgram,
    pat_slot: PatternSlot,
    provenance: ColumnProvenance,
    fact_slot: Option<FactSlot>,
    gate: &mut GateWitness,
    exact_valid: &mut PatternValidity,
) {
    if let ColumnProvenance::FactColumn { column, .. } = provenance
        && let Some(slot) = fact_slot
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
    } else if provenance == ColumnProvenance::SourceText {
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
    } else {
        *exact_valid = PatternValidity::Refused;
    }
}
