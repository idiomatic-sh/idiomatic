//! File-step input classification and ordinary input resolution helpers.

use super::types::{
    BindAccum, BindStepReach, CatalogFacts, ClassifiedBindings, FilledCandidate, PreparedAttempt,
    TailTreeSplit,
};
use crate::bind::concepts::merge::service::{
    effective_cut, engine_supply, relation_index, step_phase,
};
use crate::bind::concepts::merge::types::{BindingSlot, EngineSupply, StepPhase};
use crate::bind::types::{
    BindLanguage, BindRequest, BoundCrossing, BoundKey, InputSource, TreeNeed,
};
use crate::load::service::{PlannedEntry, compact_step_call, load_refusal, planned_rule};
use crate::load::types::{
    CompactCatalog, CompactPlannedRule, Programs, ProgramsPoint, RuleRefusal, Supply,
};
use ryo_operators::{HostedNumber, OperatorCall, RelationInput, StepNumber};
use ryo_plan::{
    lower::types::{BindingSlice, RelationSource, RuleEmit, WorkerRule},
    partition::types::{CrossingBound, NodeDemand, RuleCut, RuleSlice},
};
use ryo_relations::{
    catalog::interface::Catalog,
    catalog::types::{FactForm, Relation, RowScope, TreeReading},
    description::types::RelationName,
};
use ryo_symbols::intern::interface::InternServicePort as Intern;
use ryo_table::table::types::Count;

/// Stack capacity for inline step-reach classification before falling back to reusable heap buffers.
const INLINE_REACH_STEPS: usize = 32_usize;

/// Whether one tree capability is required by a binding's file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NeedState {
    /// Not needed by any selected file step.
    Unneeded,
    /// Needed by at least one selected file step.
    Needed,
}

/// Tree capability flags accumulated for a subset of file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
struct TreeFlags {
    /// Whether any base step requires node fields.
    fields: NeedState,
    /// Whether any step renders syntax text.
    render: NeedState,
    /// Whether any base step requires token or node words.
    words: NeedState,
}

/// Accumulator for one binding's file-step classification.
struct StepScan {
    /// Filled relation candidates across all selected file steps, tagged with gate vs tail reach.
    filled: Vec<FilledCandidate>,
    /// Declared relation names read.
    declared: Vec<RelationName>,
    /// Hosted relation numbers read.
    hosted: Vec<HostedNumber>,
    /// Tree capability needs across all selected file steps.
    all_tree: TreeFlags,
    /// Tree capability needs on gate-required file steps.
    gate_tree: TreeFlags,
}

/// Outcome of inspecting a base step before any catalog lookup.
enum BaseScanAction {
    /// Base was completely handled (hosted, given, observation, or declared).
    Handled,
    /// Base names a built-in catalog relation requiring catalog facts.
    NeedsCatalog(Relation),
}

/// Construct empty [`TreeFlags`].
const fn empty_tree_flags() -> TreeFlags {
    TreeFlags {
        fields: NeedState::Unneeded,
        render: NeedState::Unneeded,
        words: NeedState::Unneeded,
    }
}

/// Construct an empty [`StepScan`] accumulator.
fn new_step_scan() -> StepScan {
    StepScan {
        filled: Vec::new(),
        declared: Vec::new(),
        hosted: Vec::new(),
        all_tree: empty_tree_flags(),
        gate_tree: empty_tree_flags(),
    }
}

/// Visits direct producer steps required by `call`'s `Gate` (empty input proves empty output).
fn for_each_gate_operand(call: &OperatorCall, mut visit: impl FnMut(StepNumber)) {
    match call {
        OperatorCall::Antijoin(args) => visit(args.left),
        OperatorCall::Difference(args) => visit(args.left),
        OperatorCall::Worklist(args) => visit(args.from),
        OperatorCall::Axis(args) => visit(args.from),
        OperatorCall::OrderedDfs(args) => visit(args.from),
        OperatorCall::SubtreeClass(args) => visit(args.from),
        OperatorCall::AsOf(args) => {
            visit(args.left);
            visit(args.right);
        }
        OperatorCall::OrderedMatch(args) => {
            visit(args.left);
            visit(args.right);
        }
        OperatorCall::Intersection(args) => {
            for &step in &args.written_inputs.0 {
                visit(step);
            }
        }
        OperatorCall::Select(args) => {
            for source in &args.sources {
                visit(source.step);
            }
        }
        OperatorCall::Union(args) => {
            visit(args.left);
            visit(args.right);
            for &step in &args.extra {
                visit(step);
            }
        }
        OperatorCall::Base(_) | OperatorCall::Rows(_) => {}
        OperatorCall::Closure(args) | OperatorCall::Follow(args) => visit(args.edges),
        OperatorCall::Cycles(args) => visit(args.edges),
        OperatorCall::Capture(args) => visit(args.from),
        OperatorCall::Extend(args) => visit(args.from),
        OperatorCall::FitsRendered(args) => visit(args.from),
        OperatorCall::GroupCount(args) => visit(args.from),
        OperatorCall::GroupDigest(args) => visit(args.from),
        OperatorCall::GroupMax(args) | OperatorCall::GroupMin(args) => visit(args.from),
        OperatorCall::GroupOrdinal(args) => visit(args.from),
        OperatorCall::Order(args) => visit(args.from),
        OperatorCall::Prefixes(args) => visit(args.from),
        OperatorCall::Project(args) => visit(args.from),
        OperatorCall::Rank(args) => visit(args.from),
        OperatorCall::RenderSyntax(args) => visit(args.from),
        OperatorCall::Replace(args) => visit(args.from),
        OperatorCall::SourceMatches(args) => visit(args.from),
        OperatorCall::SpanBetween(args) => visit(args.from),
        OperatorCall::SpanBounds(args) => visit(args.from),
        OperatorCall::Words(args) => visit(args.from),
    }
}

/// Visits every `StepNumber` referenced inside a crossing's [`NodeDemand`].
fn for_each_demand_step(demand: &NodeDemand, visit: &mut impl FnMut(StepNumber)) {
    match demand {
        NodeDemand::Column { step, .. } => visit(*step),
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => for_each_demand_step(inner, visit),
        NodeDemand::Union(items) => {
            for item in items {
                for_each_demand_step(item, visit);
            }
        }
    }
}

/// Stack-first gate-vs-tail reachability result for up to 32 steps with heap fallback.
enum StepReachMap<'a> {
    /// Inline stack storage covering rules up to 32 steps with zero heap allocations.
    Inline {
        /// Per-step reachability slots.
        slots: [BindStepReach; INLINE_REACH_STEPS],
        /// Number of valid steps.
        len: Count,
    },
    /// Borrowed reusable heap buffer for rules exceeding 32 steps.
    Heap(&'a [BindStepReach]),
}

impl StepReachMap<'_> {
    /// Returns the classified reach of `step_index`, defaulting to [`BindStepReach::Tail`].
    #[must_use = "Inspect the step reach to classify gate vs tail reads."]
    fn get(&self, step_index: Count) -> BindStepReach {
        let idx = usize::from(step_index);
        match self {
            Self::Inline { slots, len } => slots
                .get(..usize::from(*len))
                .and_then(|slice| slice.get(idx))
                .copied()
                .unwrap_or(BindStepReach::Tail),
            Self::Heap(slice) => slice.get(idx).copied().unwrap_or(BindStepReach::Tail),
        }
    }
}

/// Stack-only backward `Gate`-reachability walk for rules with at most 32 steps.
fn classify_step_reach_inline(
    plan: &CompactCatalog,
    planned: &CompactPlannedRule,
    worker: &WorkerRule,
    cut: &RuleCut,
    emit_step: StepNumber,
) -> StepReachMap<'static> {
    let step_count = planned.step_indices.len();
    let mut slots = [BindStepReach::Tail; INLINE_REACH_STEPS];
    let mut stack = [StepNumber::from(0_usize); INLINE_REACH_STEPS];
    let mut sp = Count::from(0_usize);
    let enqueue = |step: StepNumber,
                   reach_slots: &mut [BindStepReach],
                   work_stack: &mut [StepNumber; INLINE_REACH_STEPS],
                   work_sp: &mut Count| {
        let idx = usize::from(step);
        if idx < step_count
            && step_phase(planned, cut, worker.slice, Count::from(idx)) == StepPhase::File
            && let Some(slot) = reach_slots.get_mut(idx)
            && *slot == BindStepReach::Tail
        {
            *slot = BindStepReach::Gate;
            let top = usize::from(*work_sp);
            if let Some(stack_slot) = work_stack.get_mut(top) {
                *stack_slot = step;
                *work_sp = Count::from(top + 1_usize);
            }
        }
    };
    enqueue(emit_step, &mut slots, &mut stack, &mut sp);
    if let RuleCut::Split(split) = cut {
        for crossing in &split.crossing {
            enqueue(crossing.step, &mut slots, &mut stack, &mut sp);
            match &crossing.bound {
                CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => {
                    for_each_demand_step(nodes, &mut |step| {
                        enqueue(step, &mut slots, &mut stack, &mut sp);
                    });
                }
                CrossingBound::BelowAncestorDomain(step) => {
                    enqueue(*step, &mut slots, &mut stack, &mut sp);
                }
                CrossingBound::All => {}
            }
        }
    }
    while usize::from(sp) > 0_usize {
        let next = usize::from(sp) - 1_usize;
        sp = Count::from(next);
        let Some(&step) = stack.get(next) else {
            continue;
        };
        let Some(&pool_idx) = planned.step_indices.get(usize::from(step)) else {
            continue;
        };
        let Some(call) = compact_step_call(plan, pool_idx) else {
            continue;
        };
        for_each_gate_operand(call, |operand| {
            enqueue(operand, &mut slots, &mut stack, &mut sp);
        });
    }
    StepReachMap::Inline {
        slots,
        len: Count::from(step_count),
    }
}

/// Walks backward from file-phase roots strictly along `Gate`-required inputs, classifying every
/// local step as [`BindStepReach::Gate`] or [`BindStepReach::Tail`] with zero heap allocations
/// for rules up to 32 steps and reusable `reach`/`stack` buffers for larger rules.
fn classify_step_reach_into<'a>(
    plan: &CompactCatalog,
    planned: &CompactPlannedRule,
    worker: &WorkerRule,
    cut: &RuleCut,
    emit_step: StepNumber,
    reach_buf: &'a mut Vec<BindStepReach>,
    stack_buf: &mut Vec<StepNumber>,
) -> StepReachMap<'a> {
    let step_count = planned.step_indices.len();
    if step_count <= INLINE_REACH_STEPS {
        return classify_step_reach_inline(plan, planned, worker, cut, emit_step);
    }
    reach_buf.clear();
    reach_buf.resize(step_count, BindStepReach::Tail);
    stack_buf.clear();
    let enqueue =
        |step: StepNumber, reach_slots: &mut [BindStepReach], work_stack: &mut Vec<StepNumber>| {
            let idx = usize::from(step);
            if idx < reach_slots.len()
                && step_phase(planned, cut, worker.slice, Count::from(idx)) == StepPhase::File
                && let Some(slot) = reach_slots.get_mut(idx)
                && *slot == BindStepReach::Tail
            {
                *slot = BindStepReach::Gate;
                work_stack.push(step);
            }
        };
    enqueue(emit_step, reach_buf, stack_buf);
    if let RuleCut::Split(split) = cut {
        for crossing in &split.crossing {
            enqueue(crossing.step, reach_buf, stack_buf);
            match &crossing.bound {
                CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => {
                    for_each_demand_step(nodes, &mut |step| enqueue(step, reach_buf, stack_buf));
                }
                CrossingBound::BelowAncestorDomain(step) => enqueue(*step, reach_buf, stack_buf),
                CrossingBound::All => {}
            }
        }
    }
    while let Some(step) = stack_buf.pop() {
        let Some(&pool_idx) = planned.step_indices.get(usize::from(step)) else {
            continue;
        };
        let Some(call) = compact_step_call(plan, pool_idx) else {
            continue;
        };
        for_each_gate_operand(call, |operand| enqueue(operand, reach_buf, stack_buf));
    }
    StepReachMap::Heap(reach_buf.as_slice())
}

/// Build canonical deduplicated tree needs from scanned flags with exact capacity (0 alloc when empty).
fn collect_tree_flags(flags: TreeFlags) -> Box<[TreeNeed]> {
    let count = usize::from(flags.fields == NeedState::Needed)
        + usize::from(flags.render == NeedState::Needed)
        + usize::from(flags.words == NeedState::Needed);
    let mut needs = Vec::with_capacity(count);
    if flags.fields == NeedState::Needed {
        needs.push(TreeNeed::Fields);
    }
    if flags.render == NeedState::Needed {
        needs.push(TreeNeed::Render);
    }
    if flags.words == NeedState::Needed {
        needs.push(TreeNeed::Words);
    }
    needs.into_boxed_slice()
}

/// Computes tail-only tree needs (`all` minus `gate`) in canonical order.
fn collect_tail_tree_needs(all: &[TreeNeed], gate: &[TreeNeed]) -> Box<[TreeNeed]> {
    all.iter()
        .copied()
        .filter(|need| !gate.contains(need))
        .collect()
}

/// Records a filled relation candidate into `scan.filled`, upgrading its reach to `Gate` if seen on a gate path.
fn push_filled_candidate(
    scan: &mut StepScan,
    reach: BindStepReach,
    input: RelationInput,
    relation: Relation,
) {
    if let Some(existing) = scan
        .filled
        .iter_mut()
        .find(|entry| entry.relation == relation)
    {
        if reach == BindStepReach::Gate {
            existing.reach = BindStepReach::Gate;
        }
        return;
    }
    scan.filled.push(FilledCandidate {
        input,
        relation,
        reach,
    });
}

/// Descriptor of one ordinary catalog base step passed into [`classify_catalog_base`].
#[derive(Clone, Copy)]
struct CatalogBaseSpec<'a> {
    /// Catalog scope, tree reading, and fact form metadata.
    facts: &'a CatalogFacts,
    /// Active bind language (claimed or unclaimed).
    language: BindLanguage<'a>,
    /// Lowered relation input ordinal.
    input: RelationInput,
    /// Built-in catalog relation.
    relation: Relation,
    /// Relation name for refusal messages.
    name: &'a RelationName,
    /// Whether this base step lies on a gate-required or deferred tail path.
    reach: BindStepReach,
}

/// Classify one ordinary unaliased catalog base against its catalog facts and language supplies.
fn classify_catalog_base(
    spec: CatalogBaseSpec<'_>,
    inputs: &mut [InputSource],
    scan: &mut StepScan,
) -> Result<(), RuleRefusal> {
    let CatalogBaseSpec {
        facts,
        language,
        input,
        relation,
        name,
        reach,
    } = spec;
    let index = usize::from(relation_index(input));
    if facts.scope == RowScope::Project {
        return Err(RuleRefusal::ProjectFacts { name: name.clone() });
    }
    match facts.reading {
        TreeReading::Nodes | TreeReading::TokenLinks => {
            scan.all_tree.words = NeedState::Needed;
            if reach == BindStepReach::Gate {
                scan.gate_tree.words = NeedState::Needed;
            }
        }
        TreeReading::Edges => {
            scan.all_tree.fields = NeedState::Needed;
            if reach == BindStepReach::Gate {
                scan.gate_tree.fields = NeedState::Needed;
            }
        }
        TreeReading::Places | TreeReading::Filled => {}
    }
    if engine_supply(relation) == EngineSupply::Filesystem {
        if let Some(slot) = inputs.get_mut(index) {
            *slot = InputSource::Filled(relation);
        }
        push_filled_candidate(scan, reach, input, relation);
        return Ok(());
    }
    let is_filled = match language {
        BindLanguage::Unclaimed => matches!(facts.form, FactForm::Filled { .. }),
        BindLanguage::Claimed(linked) => {
            let supply = linked
                .supplies
                .iter()
                .find(|entry| entry.relation == relation)
                .map(|entry| entry.supply);
            match supply {
                Some(Supply::Embedded) => false,
                Some(Supply::Filled) => true,
                Some(Supply::Tree | Supply::Unavailable) | None => {
                    matches!(facts.form, FactForm::Filled { .. })
                }
            }
        }
    };
    if is_filled {
        if let Some(slot) = inputs.get_mut(index) {
            *slot = InputSource::Filled(relation);
        }
        push_filled_candidate(scan, reach, input, relation);
    } else if let Some(slot) = inputs.get_mut(index) {
        *slot = InputSource::Absent;
    } else {
        // Input index outside the plan's relation table requires no slot update.
    }
    Ok(())
}

/// Handle non-catalog base sources (hosted, given, observation, declared) or request catalog lookup.
fn scan_non_catalog_base_step(
    plan: &CompactCatalog,
    worker: &WorkerRule,
    input: RelationInput,
    inputs: &mut [InputSource],
    scan: &mut StepScan,
) -> Result<BaseScanAction, RuleRefusal> {
    let input_index = usize::from(relation_index(input));
    let Some(plan_rel) = plan.relations.get(input_index) else {
        return Err(RuleRefusal::NoEngineSchema);
    };
    if let RelationSource::Hosted(number) = plan_rel.source {
        if !scan.hosted.contains(&number) {
            scan.hosted.push(number);
        }
        if let Some(slot) = inputs.get_mut(input_index) {
            *slot = InputSource::Hosted(number);
        }
        return Ok(BaseScanAction::Handled);
    }
    if worker.given.iter().any(|given| given.relation == input) {
        return Ok(BaseScanAction::Handled);
    }
    match plan_rel.source {
        RelationSource::Hosted(_) | RelationSource::Observation(_) => Ok(BaseScanAction::Handled),
        RelationSource::Declared => {
            if !scan.declared.contains(&plan_rel.name) {
                scan.declared.push(plan_rel.name.clone());
            }
            if let Some(slot) = inputs.get_mut(input_index) {
                *slot = InputSource::Named(plan_rel.name.clone());
            }
            Ok(BaseScanAction::Handled)
        }
        RelationSource::Catalog(relation) => Ok(BaseScanAction::NeedsCatalog(relation)),
    }
}

/// Classifies a binding batch against one installed relations catalog.
#[derive(Debug)]
pub(crate) struct BindingClassifier<C, I, D> {
    /// Catalog resolving built-in relation facts.
    catalog: C,
    /// Recorder shared by the enclosing binding service.
    instruments: I,
    /// Assign IDs for split-cut keys.
    dictionaries: D,
}
impl<C: Catalog, I: instrumentation::Instruments, D: Intern> BindingClassifier<C, I, D> {
    /// Intern every crossing key of a split cut into the lent owner dictionary.
    pub(crate) fn intern_crossings(
        &self,
        cut: &RuleCut,
        words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Box<[BoundCrossing]> {
        match cut {
            RuleCut::FileLocal | RuleCut::ProjectOnly => Box::new([]),
            RuleCut::Split(split) => split
                .crossing
                .iter()
                .map(|crossing| BoundCrossing {
                    keys: crossing
                        .keys
                        .iter()
                        .map(|key| BoundKey {
                            column: key.column,
                            word: self
                                .dictionaries
                                .intern(words, ryo_plan::partition::service::bytes(&key.text)),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// Bind a catalog and recorder at construction.
    pub(crate) const fn new(catalog: C, dictionaries: D, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
            dictionaries,
        }
    }
    /// Look up catalog facts for one built-in relation via `&self.catalog`.
    fn catalog_facts(&self, relation: Relation) -> CatalogFacts {
        CatalogFacts {
            scope: self.catalog.scope_of(relation),
            reading: self.catalog.tree_reading(relation),
            form: self.catalog.fact_form(relation),
        }
    }

    /// Scan the selected file steps of one binding and classify its inputs into gate vs tail paths.
    fn scan_binding_steps(
        &self,
        plan: &CompactCatalog,
        planned: &CompactPlannedRule,
        worker: &WorkerRule,
        cut: &RuleCut,
        language: BindLanguage<'_>,
        accum: &mut BindAccum<'_>,
    ) -> Result<StepScan, RuleRefusal> {
        let RuleEmit::Written(emit_info) = &planned.emit else {
            return Err(RuleRefusal::Plan(
                ryo_plan::lower::errors::PlanError::MissingEmit,
            ));
        };
        let reach_map = classify_step_reach_into(
            plan,
            planned,
            worker,
            cut,
            emit_info.step,
            &mut accum.reach_buf,
            &mut accum.stack_buf,
        );
        let inputs = &mut accum.inputs;
        let mut scan = new_step_scan();
        for (step_index, &pool_idx) in planned.step_indices.iter().enumerate() {
            if step_phase(planned, cut, worker.slice, Count::from(step_index)) != StepPhase::File {
                continue;
            }
            let Some(call) = compact_step_call(plan, pool_idx) else {
                continue;
            };
            let reach = reach_map.get(Count::from(step_index));
            match call {
                OperatorCall::RenderSyntax(_) | OperatorCall::FitsRendered(_) => {
                    scan.all_tree.render = NeedState::Needed;
                    if reach == BindStepReach::Gate {
                        scan.gate_tree.render = NeedState::Needed;
                    }
                }
                OperatorCall::Base(input) => {
                    if let BaseScanAction::NeedsCatalog(relation) =
                        scan_non_catalog_base_step(plan, worker, *input, inputs, &mut scan)?
                    {
                        let input_index = usize::from(relation_index(*input));
                        let Some(plan_rel) = plan.relations.get(input_index) else {
                            return Err(RuleRefusal::NoEngineSchema);
                        };
                        let facts = self.catalog_facts(relation);
                        if facts.scope == RowScope::Project
                            && worker.slice == BindingSlice::FileSlice
                            && let RuleSlice::Sliced(file_slice) = &planned.slice
                            && file_slice.relations.contains(&relation)
                        {
                            if let Some(slot) = inputs.get_mut(input_index) {
                                *slot = InputSource::Project(plan_rel.name.clone());
                            }
                            continue;
                        }
                        classify_catalog_base(
                            CatalogBaseSpec {
                                facts: &facts,
                                language,
                                input: *input,
                                relation,
                                name: &plan_rel.name,
                                reach,
                            },
                            inputs,
                            &mut scan,
                        )?;
                    }
                }
                OperatorCall::Antijoin(_)
                | OperatorCall::AsOf(_)
                | OperatorCall::Axis(_)
                | OperatorCall::Capture(_)
                | OperatorCall::Closure(_)
                | OperatorCall::Cycles(_)
                | OperatorCall::Difference(_)
                | OperatorCall::Extend(_)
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
                | OperatorCall::Replace(_)
                | OperatorCall::Rows(_)
                | OperatorCall::Select(_)
                | OperatorCall::SourceMatches(_)
                | OperatorCall::SpanBetween(_)
                | OperatorCall::SpanBounds(_)
                | OperatorCall::SubtreeClass(_)
                | OperatorCall::Union(_)
                | OperatorCall::Words(_)
                | OperatorCall::Worklist(_) => {}
            }
        }
        Ok(scan)
    }

    /// Classify a single requested binding before merging surviving bindings.
    fn classify_binding<'a>(
        &self,
        programs: &'a Programs,
        worker: &WorkerRule,
        language: BindLanguage<'_>,
        words: &mut ryo_symbols::intern::types::Dictionary,
        accum: &mut BindAccum<'a>,
    ) -> Result<PreparedAttempt, RuleRefusal> {
        if let Some(refusal) = load_refusal(programs, worker.rule) {
            return Err(refusal.clone());
        }
        let Some(PlannedEntry {
            plan,
            rule: planned,
        }) = planned_rule(programs, worker.rule)
        else {
            return Err(RuleRefusal::NoEngineSchema);
        };
        if accum.merge_plan.is_none() {
            accum.merge_plan = Some(plan);
            accum
                .inputs
                .resize(plan.relations.len(), InputSource::Absent);
        }
        let RuleEmit::Written(emit_info) = &planned.emit else {
            return Err(RuleRefusal::Plan(
                ryo_plan::lower::errors::PlanError::MissingEmit,
            ));
        };
        if worker.slice == BindingSlice::FileSlice && !matches!(planned.slice, RuleSlice::Sliced(_))
        {
            return Err(RuleRefusal::NoEngineSchema);
        }
        let cut = effective_cut(planned, worker.slice);
        let scan = self.scan_binding_steps(plan, planned, worker, &cut, language, accum)?;
        let tree = collect_tree_flags(scan.all_tree);
        let tail_tree_split = if scan.all_tree == scan.gate_tree {
            None
        } else {
            let gate_tree = collect_tree_flags(scan.gate_tree);
            let tail_tree = collect_tail_tree_needs(&tree, &gate_tree);
            Some(TailTreeSplit {
                gate_tree,
                tail_tree,
            })
        };
        let crossings = self.intern_crossings(&cut, words);
        Ok(PreparedAttempt {
            rule: worker.rule,
            binding: worker.binding,
            cut,
            emit: emit_info.clone(),
            filled: scan.filled,
            declared: scan.declared,
            tree,
            tail_tree_split,
            hosted: scan.hosted,
            crossings,
        })
    }

    /// Populate `inputs` for ordinary relations not visited in file steps (including project-scope catalog inputs).
    fn fill_remaining_ordinary_inputs(
        &self,
        plan: &CompactCatalog,
        language: BindLanguage<'_>,
        inputs: &mut [InputSource],
    ) {
        for (index, relation) in plan.relations.iter().enumerate() {
            let Some(slot) = inputs.get_mut(index) else {
                continue;
            };
            if !matches!(slot, InputSource::Absent) {
                continue;
            }
            match relation.source {
                RelationSource::Hosted(number) => *slot = InputSource::Hosted(number),
                RelationSource::Declared => {
                    if let BindLanguage::Claimed(linked) = language
                        && linked
                            .declares
                            .iter()
                            .any(|declared| declared.name == relation.name)
                    {
                        *slot = InputSource::Named(relation.name.clone());
                    }
                }
                RelationSource::Catalog(rel) => {
                    if self.catalog.scope_of(rel) == RowScope::Project {
                        *slot = InputSource::Project(relation.name.clone());
                    }
                }
                RelationSource::Observation(_) => {}
            }
        }
    }

    /// Partition the complete request into attempts and ordered refusals.
    pub(crate) fn classify_bindings<'a>(
        &self,
        programs: &'a Programs,
        request: &BindRequest<'_>,
        words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> ClassifiedBindings<'a> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::classify_bindings)).into(),
            || {
                let active_plan = programs.as_ref().catalogs.first();
                let relation_count = active_plan.map_or(0, |plan| plan.relations.len());
                let mut accum = BindAccum {
                    merge_plan: active_plan,
                    inputs: vec![InputSource::Absent; relation_count],
                    reach_buf: Vec::new(),
                    stack_buf: Vec::new(),
                };
                let mut slots = Vec::with_capacity(request.bindings.len());
                let mut attempts: Vec<PreparedAttempt> = Vec::new();
                let mut merge_rules: Vec<WorkerRule> = Vec::new();

                for worker in request.bindings {
                    let rule_start = self.instruments.enter(ProgramsPoint::BindRule.into());
                    match self.classify_binding(
                        programs,
                        worker,
                        request.language,
                        words,
                        &mut accum,
                    ) {
                        Ok(attempt) => {
                            let dense = Count::from(attempts.len());
                            attempts.push(attempt);
                            merge_rules.push(worker.clone());
                            slots.push(BindingSlot::Attempted {
                                dense,
                                rule: worker.rule,
                                binding: worker.binding,
                            });
                        }
                        Err(refusal) => {
                            slots.push(BindingSlot::Refused {
                                rule: worker.rule,
                                binding: worker.binding,
                                refusal,
                            });
                        }
                    }
                    self.instruments.leave(rule_start, &[]);
                }

                if let Some(plan) = accum.merge_plan {
                    self.fill_remaining_ordinary_inputs(plan, request.language, &mut accum.inputs);
                }

                ClassifiedBindings {
                    accum,
                    slots,
                    attempts,
                    merge_rules,
                }
            },
        )
    }
}
