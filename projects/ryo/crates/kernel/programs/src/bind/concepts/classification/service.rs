//! Pure file-step input classification and ordinary input resolution helpers.

use super::types::{BindStepReach, CatalogFacts, FilledCandidate};
use crate::bind::concepts::merge::service::{engine_supply, relation_index, step_phase};
use crate::bind::concepts::merge::types::{EngineSupply, StepPhase};
use crate::bind::types::{BindLanguage, InputSource, TreeNeed};
use crate::load::service::compact_step_call;
use crate::load::types::{CompactCatalog, CompactPlannedRule, RuleRefusal, Supply};
use ryo_operators::{HostedNumber, OperatorCall, RelationInput, StepNumber};
use ryo_plan::{CrossingBound, NodeDemand, RelationSource, RuleCut, WorkerRule};
use ryo_relations::{FactForm, Relation, RelationName, RowScope, TreeReading};
use ryo_table::Count;

/// Stack capacity for inline step-reach classification before falling back to reusable heap buffers.
const INLINE_REACH_STEPS: usize = 32_usize;

/// Whether one tree capability is required by a binding's file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NeedState {
    /// Not needed by any selected file step.
    Unneeded,
    /// Needed by at least one selected file step.
    Needed,
}

/// Tree capability flags accumulated for a subset of file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct TreeFlags {
    /// Whether any base step requires node fields.
    pub fields: NeedState,
    /// Whether any step renders syntax text.
    pub render: NeedState,
    /// Whether any base step requires token or node words.
    pub words: NeedState,
}

/// Accumulator for one binding's file-step classification.
pub(crate) struct StepScan {
    /// Filled relation candidates across all selected file steps, tagged with gate vs tail reach.
    pub filled: Vec<FilledCandidate>,
    /// Declared relation names read.
    pub declared: Vec<RelationName>,
    /// Hosted relation numbers read.
    pub hosted: Vec<HostedNumber>,
    /// Tree capability needs across all selected file steps.
    pub all_tree: TreeFlags,
    /// Tree capability needs on gate-required file steps.
    pub gate_tree: TreeFlags,
}

/// Outcome of inspecting a base step before any catalog lookup.
pub(crate) enum BaseScanAction {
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
pub(crate) fn new_step_scan() -> StepScan {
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
pub(crate) enum StepReachMap<'a> {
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
    pub(crate) fn get(&self, step_index: Count) -> BindStepReach {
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
pub(crate) fn classify_step_reach_into<'a>(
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
pub(crate) fn collect_tree_flags(flags: TreeFlags) -> Box<[TreeNeed]> {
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
pub(crate) fn collect_tail_tree_needs(all: &[TreeNeed], gate: &[TreeNeed]) -> Box<[TreeNeed]> {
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
pub(crate) struct CatalogBaseSpec<'a> {
    /// Catalog scope, tree reading, and fact form metadata.
    pub facts: &'a CatalogFacts,
    /// Active bind language (claimed or unclaimed).
    pub language: BindLanguage<'a>,
    /// Lowered relation input ordinal.
    pub input: RelationInput,
    /// Built-in catalog relation.
    pub relation: Relation,
    /// Relation name for refusal messages.
    pub name: &'a RelationName,
    /// Whether this base step lies on a gate-required or deferred tail path.
    pub reach: BindStepReach,
}

/// Classify one ordinary unaliased catalog base against its catalog facts and language supplies.
pub(crate) fn classify_catalog_base(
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
pub(crate) fn scan_non_catalog_base_step(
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
