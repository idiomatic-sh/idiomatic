//! Merging prepared bindings, step-phase classification, crossing key interning, and entry publishing.

use super::types::{
    BindingSlot, EngineSupply, FingerprintHasher, GivenOverlap, MergedBuild, SeedMatch,
    SliceCacheHit, SlicePlanEligibility, SliceWorkers, StepPhase,
};
use crate::bind::concepts::classification::types::{
    BindStepReach, FilledCandidate, PreparedAttempt,
};
use crate::bind::types::{
    BindEntry, BoundCrossing, BoundEmit, BoundKey, BoundRule, FilledRead, RuleReads,
    SliceCacheOutcome, SlicePlanFingerprint, TreeNeed, WeakSlicePlan,
};
use crate::load::service::{compact_step_call, planned_rule};
use crate::load::types::{
    CompactCatalog, CompactPlannedRule, LoadedRuleBinding, Programs, RuleRefusal, SharedLoadedPlan,
};
use core::hash::{Hash as _, Hasher};
use ryo_operators::{
    ColumnSet, Demand, OperatorCall, OperatorFault, PlanNodeId, PreparedProgram, RelationInput,
    RuleOrdinal, StepScope,
};
use ryo_plan::{
    lower::types::{
        BindingNumber, BindingSlice, PlanEmit, RelationSource, RuleEmit, StepNodes, WorkerRule,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::{FrozenDictionary, Intern, Lookup, TextId};
use ryo_table::{ColumnNumber, Count, NameText};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Convert a [`RelationInput`] into a slice index.
pub(crate) fn relation_index(input: RelationInput) -> Count {
    Count::from(usize::try_from(u32::from(input)).unwrap_or(usize::MAX))
}

/// Classify whether a catalog relation is supplied directly by the filesystem engine.
pub(crate) const fn engine_supply(relation: Relation) -> EngineSupply {
    if matches!(
        relation,
        Relation::FilesystemFile
            | Relation::FilesystemExecutable
            | Relation::FilesystemReadFailure
            | Relation::FilesystemLineCount
            | Relation::FilesystemLine
    ) {
        EngineSupply::Filesystem
    } else {
        EngineSupply::LanguageOrCatalog
    }
}

/// Resolve the effective cut for a binding given its selected slice.
pub(crate) fn effective_cut(planned: &CompactPlannedRule, slice: BindingSlice) -> RuleCut {
    match slice {
        BindingSlice::Ordinary => planned.cut.clone(),
        BindingSlice::FileSlice => RuleCut::FileLocal,
    }
}

/// Classify whether a step runs in the file phase under the selected cut and slice.
pub(crate) fn step_phase(
    planned: &CompactPlannedRule,
    cut: &RuleCut,
    slice: BindingSlice,
    step_index: Count,
) -> StepPhase {
    let index = usize::from(step_index);
    let scope = match slice {
        BindingSlice::FileSlice => match &planned.slice {
            RuleSlice::Sliced(file_slice) => file_slice
                .steps
                .get(index)
                .copied()
                .unwrap_or(StepScope::PerFile),
            RuleSlice::Unsliced => planned
                .scopes
                .get(index)
                .copied()
                .unwrap_or(StepScope::PerFile),
        },
        BindingSlice::Ordinary => match cut {
            RuleCut::ProjectOnly => StepScope::CrossFile,
            RuleCut::FileLocal => planned
                .scopes
                .get(index)
                .copied()
                .unwrap_or(StepScope::PerFile),
            RuleCut::Split(split) => split
                .steps
                .get(index)
                .or_else(|| planned.scopes.get(index))
                .copied()
                .unwrap_or(StepScope::PerFile),
        },
    };
    match scope {
        StepScope::PerFile => StepPhase::File,
        StepScope::CrossFile => StepPhase::Closed,
    }
}

/// Intern every crossing key of a split cut into the lent owner dictionary.
pub(crate) fn intern_crossings(cut: &RuleCut, words: &mut impl Intern) -> Box<[BoundCrossing]> {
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
                        word: words.intern(ryo_plan::partition::service::bytes(&key.text)),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Resolve the emit key column numbers from the merged prepared program when keys are written.
fn resolve_emit_keys(
    prepared: &PreparedProgram,
    emit_node: PlanNodeId,
    emit_info: &PlanEmit,
) -> Result<Box<[ColumnNumber]>, RuleRefusal> {
    if emit_info.key.is_empty() {
        return Ok(Box::new([]));
    }
    let shape = ryo_operators::prepare::service::shape(prepared, emit_node);
    if ryo_table::table::service::columns(shape).is_empty() {
        return Ok(Box::new([]));
    }
    let mut keys = Vec::with_capacity(emit_info.key.len());
    for column in &emit_info.key {
        let number =
            ryo_table::table::service::column_number(shape, NameText::from(column.as_ref()))
                .map_err(|_missing| RuleRefusal::NoEngineSchema)?;
        keys.push(number);
    }
    Ok(keys.into_boxed_slice())
}

/// Resolve demands for each filled relation candidate from the prepared merged program,
/// optionally filtering by gate vs tail [`BindStepReach`].
fn resolve_filled_reads(
    prepared: &PreparedProgram,
    dense: RuleOrdinal,
    candidates: &[FilledCandidate],
    target_reach: Option<BindStepReach>,
) -> Box<[FilledRead]> {
    let demands = ryo_operators::prepare::service::rule_demands(prepared, dense);
    candidates
        .iter()
        .filter(|candidate| target_reach.is_none_or(|reach| candidate.reach == reach))
        .map(|candidate| {
            let demand = demands
                .iter()
                .find(|entry| entry.input == candidate.input)
                .map_or_else(
                    || Demand::Columns(ColumnSet(Box::new([]))),
                    |entry| entry.demand.clone(),
                );
            FilledRead {
                relation: candidate.relation,
                demand,
            }
        })
        .collect()
}

/// Owned gate-vs-tail split emitted only when a binding actually defers tail reads.
pub(crate) struct PublishedTailSplit {
    /// Filled catalog relations on gate-required paths.
    pub gate_filled: Box<[FilledRead]>,
    /// Filled catalog relations read only on deferred tail paths.
    pub tail_filled: Box<[FilledRead]>,
    /// Tree needs on gate-required paths.
    pub gate_tree: Box<[TreeNeed]>,
    /// Tree needs read only on deferred tail paths.
    pub tail_tree: Box<[TreeNeed]>,
}

/// One published binding entry paired with its optional sparse gate-vs-tail split.
pub(crate) struct PublishedEntry {
    /// Public bind entry (accepted `BoundRule` or retained refusal).
    pub entry: BindEntry,
    /// Present only when this binding has at least one deferred tail-only filled relation or tree need.
    pub tail_split: Option<PublishedTailSplit>,
}

/// Builds one [`PublishedEntry`] for an attempted binding against the merged prepared program.
fn publish_one_attempt(
    attempt: PreparedAttempt,
    dense_ordinal: RuleOrdinal,
    merged: &Result<Arc<PreparedProgram>, OperatorFault>,
    partial_faults: &HashMap<RuleOrdinal, OperatorFault>,
    nodes: &StepNodes,
) -> PublishedEntry {
    let outcome = match merged {
        Err(global_fault) => Err(RuleRefusal::Operator(global_fault.clone())),
        Ok(program) => {
            if let Some(fault) = partial_faults.get(&dense_ordinal) {
                Err(RuleRefusal::Operator(fault.clone()))
            } else {
                let emit_node =
                    ryo_plan::lower::service::node(nodes, attempt.binding, attempt.emit.step);
                resolve_emit_keys(program, emit_node, &attempt.emit).map(|keys| {
                    let filled =
                        resolve_filled_reads(program, dense_ordinal, &attempt.filled, None);
                    let has_tail_filled = attempt
                        .filled
                        .iter()
                        .any(|cand| cand.reach == BindStepReach::Tail);
                    let tail_split =
                        (has_tail_filled || attempt.tail_tree_split.is_some()).then(|| {
                            let gate_filled = if has_tail_filled {
                                resolve_filled_reads(
                                    program,
                                    dense_ordinal,
                                    &attempt.filled,
                                    Some(BindStepReach::Gate),
                                )
                            } else {
                                filled.clone()
                            };
                            let tail_filled = if has_tail_filled {
                                resolve_filled_reads(
                                    program,
                                    dense_ordinal,
                                    &attempt.filled,
                                    Some(BindStepReach::Tail),
                                )
                            } else {
                                Box::new([])
                            };
                            let (gate_tree, tail_tree) = match attempt.tail_tree_split {
                                Some(split) => (split.gate_tree, split.tail_tree),
                                None => (attempt.tree.clone(), Box::<[TreeNeed]>::from([])),
                            };
                            PublishedTailSplit {
                                gate_filled,
                                tail_filled,
                                gate_tree,
                                tail_tree,
                            }
                        });
                    (
                        BoundRule {
                            emit: BoundEmit {
                                node: emit_node,
                                subject: attempt.emit.subject_column,
                                key: keys,
                            },
                            cut: attempt.cut,
                            reads: RuleReads {
                                filled,
                                declared: attempt.declared.into_boxed_slice(),
                                tree: attempt.tree,
                                hosted: attempt.hosted.into_boxed_slice(),
                            },
                            crossings: attempt.crossings,
                        },
                        tail_split,
                    )
                })
            }
        }
    };
    match outcome {
        Ok((rule, tail_split)) => PublishedEntry {
            entry: BindEntry {
                rule: attempt.rule,
                binding: attempt.binding,
                result: Ok(rule),
            },
            tail_split,
        },
        Err(refusal) => PublishedEntry {
            entry: BindEntry {
                rule: attempt.rule,
                binding: attempt.binding,
                result: Err(refusal),
            },
            tail_split: None,
        },
    }
}

/// Reconcile worker attempts with the shared graph, preserving input order.
#[derive(Debug)]
pub(crate) struct BindingPublisher<I> {
    /// Recorder shared with the binding owner.
    instruments: I,
}
impl<I: instrumentation::Instruments> BindingPublisher<I> {
    /// Construct the publisher once per binding service.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Publish successful attempts, early refusals, and partial preparation faults.
    pub(crate) fn publish_entries(
        &self,
        slots: Vec<BindingSlot>,
        attempts: Vec<PreparedAttempt>,
        build: &MergedBuild,
    ) -> Vec<PublishedEntry> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::publish_entries)).into(),
            || {
                let merged = &build.prepared;
                let nodes = &build.nodes;
                let dense_ordinals = build.dense_ordinals.as_deref();
                let mut partial_faults: HashMap<RuleOrdinal, OperatorFault> = HashMap::new();
                if let Ok(program) = merged {
                    for fault in ryo_operators::prepare::service::refused(program) {
                        let _entry = partial_faults
                            .entry(fault.rule)
                            .or_insert_with(|| fault.fault.clone());
                    }
                }

                let mut attempt_results: Vec<Option<PublishedEntry>> = attempts
                    .into_iter()
                    .enumerate()
                    .map(|(dense_index, attempt)| {
                        let dense_ordinal = dense_ordinals
                            .and_then(|ordinals| ordinals.get(dense_index).copied())
                            .unwrap_or_else(|| {
                                RuleOrdinal::from(u32::try_from(dense_index).unwrap_or(u32::MAX))
                            });
                        Some(publish_one_attempt(
                            attempt,
                            dense_ordinal,
                            merged,
                            &partial_faults,
                            nodes,
                        ))
                    })
                    .collect();

                let mut published = Vec::with_capacity(slots.len());
                for slot in slots {
                    let item = match slot {
                        BindingSlot::Refused {
                            rule,
                            binding,
                            refusal,
                        } => PublishedEntry {
                            entry: BindEntry {
                                rule,
                                binding,
                                result: Err(refusal),
                            },
                            tail_split: None,
                        },
                        BindingSlot::Attempted {
                            dense,
                            rule,
                            binding,
                        } => attempt_results
                            .get_mut(usize::from(dense))
                            .and_then(Option::take)
                            .unwrap_or(PublishedEntry {
                                entry: BindEntry {
                                    rule,
                                    binding,
                                    result: Err(RuleRefusal::NoEngineSchema),
                                },
                                tail_split: None,
                            }),
                    };
                    published.push(item);
                }
                published
            },
        )
    }
}

impl FingerprintHasher {
    /// Starts a new deterministic 128-bit digest state.
    const fn initial() -> Self {
        Self([0xCBF2_9CE4_8422_2325_u64, 0x8422_2325_CBF2_9CE4_u64])
    }

    /// Extracts the finished 128-bit fingerprint.
    const fn finalize(self) -> SlicePlanFingerprint {
        SlicePlanFingerprint(self.0)
    }
}

impl Hasher for FingerprintHasher {
    fn finish(&self) -> u64 {
        self.0[0] ^ self.0[1]
    }

    fn write(&mut self, bytes: &[u8]) {
        const P0: u64 = 0x9E37_79B9_7F4A_7C15_u64;
        const P1: u64 = 0xBF58_476D_1CE4_E5B9_u64;
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.0[0] = (self.0[0] ^ len).wrapping_mul(P0);
        self.0[1] = self.0[1]
            .rotate_left(13_u32)
            .wrapping_add(len)
            .wrapping_mul(P1);
        for &byte in bytes {
            self.0[0] = (self.0[0].rotate_left(7_u32) ^ u64::from(byte)).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(11_u32) ^ u64::from(byte)).wrapping_mul(P1);
        }
    }
}

/// Computes a deterministic 128-bit content fingerprint over `programs` and `compact` for
/// pointer-free `FileSlice` shared-plan cache lookup.
pub(crate) fn slice_plan_fingerprint(
    programs: &Programs,
    compact: &CompactCatalog,
    shared: &SharedLoadedPlan,
) -> SlicePlanFingerprint {
    let mut hasher = FingerprintHasher::initial();
    let state = programs.as_ref();
    u32::from(state.absent).hash(&mut hasher);
    let sym_count = u64::from(state.symbols.count());
    sym_count.hash(&mut hasher);
    for raw in 0_u64..sym_count {
        if let Ok(slot) = u32::try_from(raw) {
            let bytes: &[u8] = state.symbols.text(TextId::from(slot)).into();
            bytes.hash(&mut hasher);
        }
    }
    compact.relations.len().hash(&mut hasher);
    for rel in &compact.relations {
        rel.name.as_ref().hash(&mut hasher);
        hash_relation_source(rel.source, &mut hasher);
        hash_shape(&rel.shape, &mut hasher);
    }
    compact.step_pool.len().hash(&mut hasher);
    for call in &compact.step_pool {
        call.hash(&mut hasher);
    }
    for rule in &compact.rules {
        if !shared.rule_bindings.contains_key(&rule.rule) {
            continue;
        }
        rule.rule.hash(&mut hasher);
        rule.step_indices.hash(&mut hasher);
        rule.scopes.hash(&mut hasher);
        hash_rule_emit(&rule.emit, &mut hasher);
        hash_rule_cut(&rule.cut, &mut hasher);
        match &rule.slice {
            RuleSlice::Unsliced => 0_u8.hash(&mut hasher),
            RuleSlice::Sliced(slice) => {
                1_u8.hash(&mut hasher);
                slice.steps.hash(&mut hasher);
            }
        }
    }
    hasher.finalize()
}

/// Hashes every column name and cell kind of `shape`.
fn hash_shape(shape: &ryo_table::Shape, hasher: &mut FingerprintHasher) {
    let cols = ryo_table::table::service::columns(shape);
    cols.len().hash(hasher);
    for col in cols {
        col.name.as_ref().hash(hasher);
        core::mem::discriminant(&col.kind).hash(hasher);
    }
}

/// Hashes a [`RelationSource`] including its inner catalog, hosted, or observation payload.
fn hash_relation_source(source: RelationSource, hasher: &mut FingerprintHasher) {
    match source {
        RelationSource::Catalog(rel) => {
            0_u8.hash(hasher);
            rel.hash(hasher);
        }
        RelationSource::Declared => 1_u8.hash(hasher),
        RelationSource::Hosted(num) => {
            2_u8.hash(hasher);
            num.hash(hasher);
        }
        RelationSource::Observation(obs) => {
            3_u8.hash(hasher);
            obs.hash(hasher);
        }
    }
}

/// Hashes a [`RuleEmit`] including step, subject, subject column, and deduplication keys.
fn hash_rule_emit(emit: &RuleEmit, hasher: &mut FingerprintHasher) {
    match emit {
        RuleEmit::Unwritten => 0_u8.hash(hasher),
        RuleEmit::Written(info) => {
            1_u8.hash(hasher);
            info.step.hash(hasher);
            info.subject.hash(hasher);
            info.subject_column.hash(hasher);
            info.key.len().hash(hasher);
            for key_col in &info.key {
                key_col.as_ref().hash(hasher);
            }
        }
    }
}

/// Hashes a [`RuleCut`] including split emit scope, step scopes, and crossing descriptors.
fn hash_rule_cut(cut: &RuleCut, hasher: &mut FingerprintHasher) {
    match cut {
        RuleCut::FileLocal => 0_u8.hash(hasher),
        RuleCut::ProjectOnly => 1_u8.hash(hasher),
        RuleCut::Split(split) => {
            2_u8.hash(hasher);
            split.emit.hash(hasher);
            split.steps.hash(hasher);
            split.crossing.len().hash(hasher);
            for crossing in &split.crossing {
                crossing.step.hash(hasher);
                match crossing.subject {
                    ryo_operators::SubjectScope::AllRows => 0_u8.hash(hasher),
                    ryo_operators::SubjectScope::AdmittedBy(col) => {
                        1_u8.hash(hasher);
                        col.hash(hasher);
                    }
                }
                hash_shape(&crossing.shape, hasher);
            }
        }
    }
}

/// Looks up `fingerprint` in `entries`, pruning expired weak entries in place.
pub(crate) fn lookup_slice_cache(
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
pub(crate) fn record_slice_cache(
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

/// Checks in O(1) without mutating `words` whether `words` was seeded from `seed`.
pub(crate) fn words_match_seed(seed: &FrozenDictionary, words: &impl Lookup) -> SeedMatch {
    let seed_count = u64::from(seed.count());
    if seed_count == 0_u64 {
        return SeedMatch::Matches;
    }
    if u64::from(words.count()) < seed_count {
        return SeedMatch::Differs;
    }
    let Ok(last) = u32::try_from(seed_count - 1_u64) else {
        return SeedMatch::Differs;
    };
    for raw in [0_u32, last] {
        let id = TextId::from(raw);
        if seed.text(id) != words.text(id) {
            return SeedMatch::Differs;
        }
    }
    SeedMatch::Matches
}

/// Reports whether `worker.given` overrides any base relation read by `worker.rule`.
pub(crate) fn worker_touches_given(programs: &Programs, worker: &WorkerRule) -> GivenOverlap {
    if worker.given.is_empty() {
        return GivenOverlap::Disjoint;
    }
    let Some(entry) = planned_rule(programs, worker.rule) else {
        return GivenOverlap::Overlaps;
    };
    let touches = entry.rule.step_indices.iter().any(|&pool_idx| {
        matches!(
            compact_step_call(entry.plan, pool_idx),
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
pub(crate) fn bindings_eligible_for_slice_plan(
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
            let compatible =
                planned_rule(programs, worker.rule).is_some_and(|entry| match &entry.rule.slice {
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
pub(crate) fn remap_slice_plan(
    slice_plan: Arc<SharedLoadedPlan>,
    merge_rules: &[WorkerRule],
) -> Option<MergedBuild> {
    let mut remapped = BTreeMap::new();
    let mut dense_ordinals = Vec::with_capacity(merge_rules.len());
    for worker in merge_rules {
        let loaded = slice_plan.rule_bindings.get(&worker.rule)?;
        let ryo_plan::lower::types::BindingNodes::Present(steps) =
            ryo_plan::lower::service::binding_nodes(&slice_plan.nodes, loaded.binding)
        else {
            return None;
        };
        let _prev = remapped.insert(worker.binding, steps.to_vec());
        dense_ordinals.push(loaded.dense);
    }
    Some(MergedBuild {
        prepared: Ok(Arc::clone(&slice_plan.plan)),
        nodes: ryo_plan::lower::service::step_nodes(remapped),
        dense_ordinals: Some(dense_ordinals),
        slice_plan: Some(slice_plan),
    })
}

/// Builds the canonical load-wide `FileSlice` worker rules for every rule in `shared`.
pub(crate) fn build_slice_workers(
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
pub(crate) fn try_reuse_shared_plan(
    programs: &Programs,
    merge_rules: &[WorkerRule],
    words: &impl Lookup,
) -> Option<MergedBuild> {
    if merge_rules.is_empty() {
        return None;
    }
    let shared: &SharedLoadedPlan = programs.as_ref().shared_build.as_ref()?;
    if usize::from(ryo_operators::prepare::service::node_count(&shared.plan)) == 0_usize {
        return None;
    }
    if words_match_seed(&programs.as_ref().symbols, words) != SeedMatch::Matches {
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
                planned_rule(programs, worker.rule).is_some_and(|entry| match &entry.rule.slice {
                    RuleSlice::Unsliced => true,
                    RuleSlice::Sliced(slice) => slice.steps == entry.rule.scopes,
                })
            }
        };
        if !slice_matches || worker_touches_given(programs, worker) != GivenOverlap::Disjoint {
            return None;
        }
        let loaded = shared.rule_bindings.get(&worker.rule)?;
        let ryo_plan::lower::types::BindingNodes::Present(steps) =
            ryo_plan::lower::service::binding_nodes(&shared.nodes, loaded.binding)
        else {
            return None;
        };
        let _prev = remapped.insert(worker.binding, steps.to_vec());
        dense_ordinals.push(loaded.dense);
    }
    Some(MergedBuild {
        prepared: Ok(Arc::clone(&shared.plan)),
        nodes: ryo_plan::lower::service::step_nodes(remapped),
        dense_ordinals: Some(dense_ordinals),
        slice_plan: None,
    })
}
