//! Owner-side binding service, `BoundPrograms` constructor, and read-only selectors.
use super::interface::BindServicePort;
use super::types;
use super::types::BoundBindingsView;
use super::types::BoundCrossingsView;
use super::types::BoundCutView;
use super::types::BoundEmitView;
use super::types::BoundGateReadsView;
use super::types::BoundInputView;
use super::types::BoundNodeView;
use super::types::BoundParts;
use super::types::BoundPlanView;
use super::types::BoundReadsView;
use super::types::SlicePlanFingerprint;
use super::types::{
    BindLanguage, BindRequest, BoundPlan, BoundPrograms, BoundRule, BoundState, BoundStateRef,
    GateReads, InputSource, SliceCacheOutcome, TailSplit, WeakSlicePlan,
};
use crate::bind::concepts::binding_merge::interface::BindingMergeServicePort;
use crate::bind::concepts::binding_merge::types::GivenOverlap;
use crate::bind::concepts::binding_merge::types::GraphReuse;
use crate::bind::concepts::binding_merge::types::PublishedReads;
use crate::bind::concepts::binding_merge::types::{
    MergedBuild, PublishedEntry, SliceCacheHit, SlicePlanEligibility, SliceWorkers,
};
use crate::bind::concepts::classification::interface::ClassificationServicePort;
use crate::bind::concepts::classification::types::ClassifiedBindings;
use crate::bind::concepts::classification::types::MergeSource;
use crate::bind::concepts::classification::types::PreparedAttempts;
use crate::load::errors::RuleRefusal;
use crate::load::types::CompactCatalog;
use crate::load::types::PlanLookup;
use crate::load::types::Programs;
use crate::load::types::ProgramsOutcome;
use crate::load::types::ProgramsPoint;
use crate::load::types::RowCounts;
use crate::load::types::SharedLoadedPlan;
use crate::load::types::{LoadedRuleBinding, WorkerPlan};
use crate::selection::interface::SelectedServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::LogicalInputs;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::lower::types::{BindingNodes, BindingSlice};
use ryo_plan::partition::types::RuleSlice;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::BodyMatch;
use ryo_symbols::lookup::types::TextCount;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet};
use std::ops::Index;
use std::sync::{Arc, Mutex, PoisonError};

/// Concrete [`BindServicePort`] service holding its injected collaborators.
#[derive(Debug)]
pub(super) struct BindService<L, G, P, C, M, D, I> {
    /// Plan lowering/merging collaborator.
    lower: L,
    /// Capture merged logical programs before releasing the source plan.
    logical: G,
    /// Operators preparation collaborator.
    prepare: P,
    /// Classifies file steps before the surviving workers are merged.
    classifier: C,
    /// Publishes the outcomes of merged preparation.
    publisher: M,
    /// Opens independent symbol suffixes for binding.
    dictionaries: D,
    /// Measuring adapter.
    instruments: I,
    /// Weak cache of active loads' `FileSlice` prepared graphs shared across sibling language groups.
    slice_cache: Mutex<Vec<WeakSlicePlan>>,
}
impl<L, G, P, C, M, D, I> SelectedServicePort for BindService<L, G, P, C, M, D, I> {}

impl<
    L: LowerServicePort,
    G: LogicalProgramServicePort + Send + Sync,
    P: Prepare + Send,
    C: ClassificationServicePort,
    M: BindingMergeServicePort,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
> BindService<L, G, P, C, M, D, I>
{
    /// Receives the dependencies used to merge, prepare, classify, and measure a bind.
    #[must_use = "Constructing BindService has no effect unless BindServicePort::bind is called."]
    pub(super) fn new(
        lower: L,
        logical: G,
        prepare: P,
        classifier: C,
        publisher: M,
        dictionaries: D,
        instruments: I,
    ) -> Self {
        Self {
            lower,
            logical,
            prepare,
            classifier,
            dictionaries,
            publisher,
            instruments,
            slice_cache: Mutex::new(Vec::new()),
        }
    }

    /// Lower and prepare a merged graph when the load-time shared plan cannot be reused.
    fn build_merged_program(
        &self,
        compact: &CompactCatalog,
        merge_rules: &[WorkerRule],
        kind_words: &[CellWord],
        words: &mut Dictionary,
    ) -> MergedBuild {
        let temp_plan = WorkerPlan::from((compact, merge_rules)).0;
        let merged = self.lower.logical(&temp_plan, merge_rules);
        let owned_logical = {
            let inputs = LogicalInputs::from(&merged);
            let borrowed = self.lower.program(&inputs);
            self.logical.capture_logical(&borrowed)
        };
        let step_nodes = StepNodes::from(merged);
        drop(temp_plan);
        let lists = self.logical.borrow_owned_lists(&owned_logical);
        let logical = self.logical.build_borrowed_logical(&owned_logical, &lists);
        let prepared = self
            .prepare
            .prepare(&logical, kind_words, words)
            .map(Arc::new);
        drop(logical);
        drop(lists);
        drop(owned_logical);
        MergedBuild {
            prepared,
            nodes: step_nodes,
            reuse: GraphReuse::Fresh,
        }
    }

    /// Reuses or builds once a load-wide `SharedSlicePlan` when surviving bindings are eligible
    /// for shared-plan reuse except for `BindingSlice::FileSlice` scope promotion.
    fn try_reuse_or_build_slice_plan(
        &self,
        programs: &Programs,
        compact: &CompactCatalog,
        merge_rules: &[WorkerRule],
    ) -> Option<MergedBuild> {
        if merge_rules.is_empty() {
            return None;
        }
        let shared: &SharedLoadedPlan = programs.0.0.shared_build.as_ref()?;
        if usize::from(PreparedOverview::from(shared.plan.as_ref()).node_count) == 0_usize {
            return None;
        }
        if bindings_eligible_for_slice_plan(programs, shared, merge_rules)
            != SlicePlanEligibility::Eligible
        {
            return None;
        }

        let fingerprint = SlicePlanFingerprint::from((programs, compact, shared));
        let cached = {
            let mut guard = self
                .slice_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            lookup_slice_cache(&mut guard, fingerprint)
        };
        match cached {
            SliceCacheHit::Shared(slice_plan) => {
                return remap_slice_plan(slice_plan, merge_rules);
            }
            SliceCacheHit::Failed => return None,
            SliceCacheHit::Miss => {}
        }

        let Some(SliceWorkers {
            workers: slice_workers,
            rule_bindings,
        }) = build_slice_workers(compact, shared)
        else {
            let mut guard = self
                .slice_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            record_slice_cache(&mut guard, fingerprint, SliceCacheOutcome::Failed);
            return None;
        };

        let mut slice_dict = self.dictionaries.seeded(&programs.0.0.symbols);
        let seed_count = TextCount::from(&slice_dict);
        let built = self.build_merged_program(compact, &slice_workers, &[], &mut slice_dict);
        if TextCount::from(&slice_dict) != seed_count {
            let mut guard = self
                .slice_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            record_slice_cache(&mut guard, fingerprint, SliceCacheOutcome::Failed);
            return None;
        }
        let Ok(plan) = built.prepared else {
            let mut guard = self
                .slice_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            record_slice_cache(&mut guard, fingerprint, SliceCacheOutcome::Failed);
            return None;
        };
        let slice_plan = Arc::new(SharedLoadedPlan {
            plan,
            nodes: built.nodes,
            rule_bindings,
        });
        {
            let mut guard = self
                .slice_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            record_slice_cache(
                &mut guard,
                fingerprint,
                SliceCacheOutcome::Shared(Arc::downgrade(&slice_plan)),
            );
        }
        remap_slice_plan(slice_plan, merge_rules)
    }
}

impl<
    L: LowerServicePort,
    G: LogicalProgramServicePort + Send + Sync,
    P: Prepare + Send,
    C: ClassificationServicePort,
    M: BindingMergeServicePort,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
> BindServicePort for BindService<L, G, P, C, M, D, I>
{
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut Dictionary,
    ) -> BoundPrograms {
        let bind_start = self.instruments.enter(ProgramsPoint::Bind.into());
        let ClassifiedBindings {
            merge_plan,
            inputs,
            slots,
            attempts,
            merge_rules,
        } = self.classifier.classify_bindings(programs, &request, words);

        let kind_words = match request.language {
            BindLanguage::Claimed(_) => request.kind_words,
            BindLanguage::Unclaimed => &[],
        };
        // A loaded graph was prepared without language words and against this precise
        // frozen dictionary. Matching endpoint spellings cannot prove seed identity.
        let seed = &programs.0.0.symbols;
        let reusable = kind_words.is_empty()
            && !merge_rules.is_empty()
            && programs.0.0.shared_build.is_some()
            && (BodyMatch::from((seed, self.dictionaries.base(words))) == BodyMatch::Shared
                || (TextCount::from(&*words) == TextCount::from(seed)
                    && BodyMatch::from((seed, &self.dictionaries.share(words)))
                        == BodyMatch::Shared));
        let build = if reusable && let Some(reused) = try_reuse_shared_plan(programs, &merge_rules)
        {
            reused
        } else if reusable
            && let MergeSource::Catalog(compact) = merge_plan
            && let Some(reused_slice) =
                self.try_reuse_or_build_slice_plan(programs, compact, &merge_rules)
        {
            reused_slice
        } else {
            match merge_plan {
                MergeSource::Catalog(compact) if !merge_rules.is_empty() => {
                    self.build_merged_program(compact, &merge_rules, kind_words, words)
                }
                MergeSource::Empty | MergeSource::Catalog(_) => MergedBuild {
                    prepared: Ok(Arc::new(PreparedProgram::default())),
                    nodes: StepNodes::from(BTreeMap::new()),
                    reuse: GraphReuse::Fresh,
                },
            }
        };

        let published =
            self.publisher
                .publish_entries(slots.into(), PreparedAttempts(attempts), &build);
        for item in &published.0 {
            let outcome = if item.entry.result.is_ok() {
                ProgramsOutcome::Accepted.into()
            } else {
                ProgramsOutcome::Refused.into()
            };
            self.instruments
                .outcome(ProgramsPoint::BindRule.into(), outcome);
        }
        let accepted_count = Count::from(
            published
                .0
                .iter()
                .filter(|item| item.entry.result.is_ok())
                .count(),
        );
        let final_plan = match (build.prepared, build.reuse) {
            (Ok(_), GraphReuse::Slice(_, slice_plan)) => BoundPlan::SharedSlice(slice_plan),
            (Ok(plan), GraphReuse::Fresh | GraphReuse::Loaded(_)) => BoundPlan::Direct(plan),
            (Err(_), _) => BoundPlan::Direct(Arc::new(PreparedProgram::default())),
        };
        let bound = bound_programs_shared(final_plan, build.nodes, inputs, published.into());
        self.instruments.leave(
            bind_start,
            &RowCounts::from((Count::from(request.bindings.len()), accepted_count)).0,
        );
        bound
    }
}

impl From<BoundParts> for BoundPrograms {
    fn from(
        BoundParts {
            plan,
            nodes,
            inputs,
            bindings,
        }: BoundParts,
    ) -> Self {
        let published = bindings
            .into_iter()
            .map(|entry| PublishedEntry {
                entry,
                tail_split: PublishedReads::GateOnly,
            })
            .collect();
        bound_programs_shared(BoundPlan::Direct(Arc::new(plan)), nodes, inputs, published)
    }
}

/// Internal constructor accepting a shared [`BoundPlan`] and optional sparse gate-vs-tail splits.
fn bound_programs_shared(
    plan: BoundPlan,
    nodes: StepNodes,
    inputs: Vec<InputSource>,
    bindings: Vec<PublishedEntry>,
) -> BoundPrograms {
    let mut refusals = BTreeMap::new();
    let mut bound_rules = Vec::new();
    let mut tail_splits = Vec::new();
    let mut bound_index = BTreeMap::new();
    let mut grouped: BTreeMap<RuleOrdinal, Vec<BindingNumber>> = BTreeMap::new();
    for item in bindings {
        match item.entry.result {
            Ok(rule) => {
                let pos = Count::from(bound_rules.len());
                bound_rules.push(rule);
                if let PublishedReads::Split(split) = item.tail_split {
                    tail_splits.push(TailSplit {
                        position: pos,
                        gate_filled: split.gate_filled,
                        tail_filled: split.tail_filled,
                        gate_tree: split.gate_tree,
                        tail_tree: split.tail_tree,
                    });
                }
                let _prev = bound_index.insert(item.entry.binding, pos);
                grouped
                    .entry(item.entry.rule)
                    .or_default()
                    .push(item.entry.binding);
            }
            Err(refusal) => {
                let _prev = refusals.insert(item.entry.binding, refusal);
            }
        }
    }
    let by_rule = grouped
        .into_iter()
        .map(|(rule, list)| (rule, list.into_boxed_slice()))
        .collect();
    types::bound_programs(BoundState {
        plan,
        nodes,
        inputs,
        refusals,
        bound_rules,
        tail_splits,
        bound_index,
        by_rule,
    })
}

/// Keep the original refusal for failed bindings and distinguish an unknown binding.
fn bound_rule(
    programs: &BoundPrograms,
    binding: BindingNumber,
) -> Result<&BoundRule, &RuleRefusal> {
    let state = BoundStateRef::from(programs).0;
    state
        .bound_index
        .get(&binding)
        .and_then(|pos| state.bound_rules.get(usize::from(*pos)))
        .ok_or_else(|| {
            state
                .refusals
                .get(&binding)
                .unwrap_or(&RuleRefusal::MissingRecord)
        })
}

/// Looks up `fingerprint` in `entries`, pruning expired weak entries in place.
fn lookup_slice_cache(
    entries: &mut Vec<WeakSlicePlan>,
    fingerprint: SlicePlanFingerprint,
) -> SliceCacheHit {
    entries.retain(|entry| match &entry.outcome {
        SliceCacheOutcome::Shared(weak) => weak.strong_count() > 0_usize,
        SliceCacheOutcome::Failed => true,
    });
    for entry in entries.iter() {
        if entry.fingerprint != fingerprint {
            continue;
        }
        return match &entry.outcome {
            SliceCacheOutcome::Shared(weak) => weak
                .upgrade()
                .map_or(SliceCacheHit::Miss, SliceCacheHit::Shared),
            SliceCacheOutcome::Failed => SliceCacheHit::Failed,
        };
    }
    SliceCacheHit::Miss
}

/// Stores `outcome` for `fingerprint` in `entries`, pruning expired weak entries and bounding
/// cached failure sentinels.
fn record_slice_cache(
    entries: &mut Vec<WeakSlicePlan>,
    fingerprint: SlicePlanFingerprint,
    outcome: SliceCacheOutcome,
) {
    const MAX_FAILED_SLICE_ENTRIES: usize = 32_usize;
    entries.retain(|entry| {
        entry.fingerprint != fingerprint
            && match &entry.outcome {
                SliceCacheOutcome::Shared(weak) => weak.strong_count() > 0_usize,
                SliceCacheOutcome::Failed => true,
            }
    });
    if matches!(outcome, SliceCacheOutcome::Failed) {
        let failed_count = entries
            .iter()
            .filter(|entry| matches!(entry.outcome, SliceCacheOutcome::Failed))
            .count();
        if failed_count >= MAX_FAILED_SLICE_ENTRIES
            && let Some(pos) = entries
                .iter()
                .position(|entry| matches!(entry.outcome, SliceCacheOutcome::Failed))
        {
            let _removed = entries.remove(pos);
        }
    }
    entries.push(WeakSlicePlan {
        fingerprint,
        outcome,
    });
}

/// Reports whether `worker.given` overrides any base relation read by `worker.rule`.
fn worker_touches_given(programs: &Programs, worker: &WorkerRule) -> GivenOverlap {
    if worker.given.is_empty() {
        return GivenOverlap::Disjoint;
    }
    let Some(entry) = PlanLookup::from((programs, worker.rule)).0 else {
        return GivenOverlap::Overlaps;
    };
    let touches = entry.rule.step_indices.iter().any(|&pool_idx| {
        matches!(
            entry.plan.step_pool.get(usize::from(pool_idx)),
            Some(OperatorCall::Base(rel))
                if worker.given.iter().any(|given| given.relation == *rel)
        )
    });
    if touches {
        GivenOverlap::Overlaps
    } else {
        GivenOverlap::Disjoint
    }
}

/// Checks whether every surviving binding is distinct, present in `shared`, slice-compatible with
/// the load-wide `FileSlice` plan, and free of live `given` overrides.
fn bindings_eligible_for_slice_plan(
    programs: &Programs,
    shared: &SharedLoadedPlan,
    merge_rules: &[WorkerRule],
) -> SlicePlanEligibility {
    let mut seen_rules = HashSet::with_capacity(merge_rules.len());
    for worker in merge_rules {
        if !seen_rules.insert(worker.rule)
            || !shared.rule_bindings.contains_key(&worker.rule)
            || worker_touches_given(programs, worker) != GivenOverlap::Disjoint
        {
            return SlicePlanEligibility::Ineligible;
        }
        if worker.slice == BindingSlice::Ordinary {
            let compatible = PlanLookup::from((programs, worker.rule))
                .0
                .is_some_and(|entry| match &entry.rule.slice {
                    RuleSlice::Unsliced => true,
                    RuleSlice::Sliced(slice) => slice.steps == entry.rule.scopes,
                });
            if !compatible {
                return SlicePlanEligibility::Ineligible;
            }
        }
    }
    SlicePlanEligibility::Eligible
}

/// Remaps `merge_rules` onto a shared load-wide `FileSlice` [`SharedLoadedPlan`].
fn remap_slice_plan(
    slice_plan: Arc<SharedLoadedPlan>,
    merge_rules: &[WorkerRule],
) -> Option<MergedBuild> {
    let mut remapped = BTreeMap::new();
    let mut dense_ordinals = Vec::with_capacity(merge_rules.len());
    for worker in merge_rules {
        let loaded = slice_plan.rule_bindings.get(&worker.rule)?;
        let BindingNodes::Present(steps) = BindingNodes::from((&slice_plan.nodes, loaded.binding))
        else {
            return None;
        };
        let _prev = remapped.insert(worker.binding, steps.to_vec());
        dense_ordinals.push(loaded.dense);
    }
    Some(MergedBuild {
        prepared: Ok(Arc::clone(&slice_plan.plan)),
        nodes: StepNodes::from(remapped),
        reuse: GraphReuse::Slice(dense_ordinals, slice_plan),
    })
}

/// Builds the canonical load-wide `FileSlice` worker rules for every rule in `shared`.
fn build_slice_workers(
    compact: &CompactCatalog,
    shared: &SharedLoadedPlan,
) -> Option<SliceWorkers> {
    let mut workers = Vec::with_capacity(shared.rule_bindings.len());
    let mut rule_bindings = HashMap::with_capacity(shared.rule_bindings.len());
    for compact_rule in &compact.rules {
        if !shared.rule_bindings.contains_key(&compact_rule.rule) {
            continue;
        }
        let dense_idx = workers.len();
        let Ok(dense_raw) = u32::try_from(dense_idx) else {
            return None;
        };
        let binding = BindingNumber(Count::from(dense_idx));
        let slice = match compact_rule.slice {
            RuleSlice::Sliced(_) => BindingSlice::FileSlice,
            RuleSlice::Unsliced => BindingSlice::Ordinary,
        };
        workers.push(WorkerRule {
            rule: compact_rule.rule,
            given: Vec::new(),
            binding,
            slice,
        });
        let _prev = rule_bindings.insert(
            compact_rule.rule,
            LoadedRuleBinding {
                binding,
                dense: RuleOrdinal::from(dense_raw),
            },
        );
    }
    Some(SliceWorkers {
        workers,
        rule_bindings,
    })
}

/// Reuses `LoadService`'s shared `PreparedProgram` via `Arc::clone` when every surviving binding
/// uses an ordinary unparameterized slice over a distinct load-admitted rule and shares the load dictionary.
fn try_reuse_shared_plan(programs: &Programs, merge_rules: &[WorkerRule]) -> Option<MergedBuild> {
    if merge_rules.is_empty() {
        return None;
    }
    let shared: &SharedLoadedPlan = programs.0.0.shared_build.as_ref()?;
    if usize::from(PreparedOverview::from(shared.plan.as_ref()).node_count) == 0_usize {
        return None;
    }
    let mut seen_rules = HashSet::with_capacity(merge_rules.len());
    let mut remapped = BTreeMap::new();
    let mut dense_ordinals = Vec::with_capacity(merge_rules.len());
    for worker in merge_rules {
        if !seen_rules.insert(worker.rule) {
            return None;
        }
        let slice_matches = match worker.slice {
            BindingSlice::Ordinary => true,
            BindingSlice::FileSlice => {
                PlanLookup::from((programs, worker.rule))
                    .0
                    .is_some_and(|entry| match &entry.rule.slice {
                        RuleSlice::Unsliced => true,
                        RuleSlice::Sliced(slice) => slice.steps == entry.rule.scopes,
                    })
            }
        };
        if !slice_matches || worker_touches_given(programs, worker) != GivenOverlap::Disjoint {
            return None;
        }
        let loaded = shared.rule_bindings.get(&worker.rule)?;
        let BindingNodes::Present(steps) = BindingNodes::from((&shared.nodes, loaded.binding))
        else {
            return None;
        };
        let _prev = remapped.insert(worker.binding, steps.to_vec());
        dense_ordinals.push(loaded.dense);
    }
    Some(MergedBuild {
        prepared: Ok(Arc::clone(&shared.plan)),
        nodes: StepNodes::from(remapped),
        reuse: GraphReuse::Loaded(dense_ordinals),
    })
}

impl<'a> From<&'a BoundPrograms> for BoundPlanView<'a> {
    fn from(programs: &'a BoundPrograms) -> Self {
        Self(match &BoundStateRef::from(programs).0.plan {
            BoundPlan::Direct(plan) => plan,
            BoundPlan::SharedSlice(shared) => &shared.plan,
        })
    }
}
impl<'a> From<(&'a BoundPrograms, BindingNumber)> for BoundCutView<'a> {
    fn from((programs, binding): (&'a BoundPrograms, BindingNumber)) -> Self {
        Self(bound_rule(programs, binding).map(|record| &record.cut))
    }
}
impl<'a> From<(&'a BoundPrograms, BindingNumber, StepNumber)> for BoundNodeView<'a> {
    fn from((programs, binding, step): (&'a BoundPrograms, BindingNumber, StepNumber)) -> Self {
        Self(bound_rule(programs, binding).and_then(|_| {
            BoundStateRef::from(programs)
                .0
                .nodes
                .as_ref()
                .get(&binding)
                .and_then(|steps| steps.get(usize::from(step)))
                .copied()
                .ok_or(&RuleRefusal::MissingRecord)
        }))
    }
}
impl<'a> From<(&'a BoundPrograms, BindingNumber)> for BoundEmitView<'a> {
    fn from((programs, binding): (&'a BoundPrograms, BindingNumber)) -> Self {
        Self(bound_rule(programs, binding).map(|record| &record.emit))
    }
}
impl<'a> From<(&'a BoundPrograms, BindingNumber)> for BoundReadsView<'a> {
    fn from((programs, binding): (&'a BoundPrograms, BindingNumber)) -> Self {
        Self(bound_rule(programs, binding).map(|record| &record.reads))
    }
}
impl<'a> From<(&'a BoundPrograms, BindingNumber)> for BoundGateReadsView<'a> {
    fn from((programs, binding): (&'a BoundPrograms, BindingNumber)) -> Self {
        let state = BoundStateRef::from(programs).0;
        if let Some(&position) = state.bound_index.get(&binding) {
            if let Ok(idx) = state
                .tail_splits
                .binary_search_by_key(&position, |split| split.position)
                && let Some(split) = state.tail_splits.get(idx)
            {
                return Self(Ok(GateReads {
                    gate_filled: &split.gate_filled,
                    tail_filled: &split.tail_filled,
                    gate_tree: &split.gate_tree,
                    tail_tree: &split.tail_tree,
                }));
            }
            let reads = &Index::index(&state.bound_rules, usize::from(position)).reads;
            return Self(Ok(GateReads {
                gate_filled: &reads.filled,
                tail_filled: &[],
                gate_tree: &reads.tree,
                tail_tree: &[],
            }));
        }
        Self(Err(state
            .refusals
            .get(&binding)
            .unwrap_or(&RuleRefusal::MissingRecord)))
    }
}
impl<'a> From<(&'a BoundPrograms, RelationInput)> for BoundInputView {
    fn from((programs, input): (&'a BoundPrograms, RelationInput)) -> Self {
        Self(
            BoundStateRef::from(programs)
                .0
                .inputs
                .get(usize::try_from(u32::from(input)).unwrap_or(usize::MAX))
                .cloned()
                .unwrap_or(InputSource::Absent),
        )
    }
}
impl<'a> From<(&'a BoundPrograms, BindingNumber)> for BoundCrossingsView<'a> {
    fn from((programs, binding): (&'a BoundPrograms, BindingNumber)) -> Self {
        Self(bound_rule(programs, binding).map(|record| record.crossings.as_ref()))
    }
}
impl<'a> From<(&'a BoundPrograms, RuleOrdinal)> for BoundBindingsView<'a> {
    fn from((programs, rule): (&'a BoundPrograms, RuleOrdinal)) -> Self {
        Self(
            BoundStateRef::from(programs)
                .0
                .by_rule
                .get(&rule)
                .map_or(&[], |list| list),
        )
    }
}
