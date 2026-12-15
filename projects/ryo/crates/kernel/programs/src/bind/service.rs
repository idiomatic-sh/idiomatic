//! Owner-side binding service, `BoundPrograms` constructor, and read-only selectors.

use super::interface::Bind;
use super::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundPlan, BoundPrograms,
    BoundRule, BoundState, GateReads, InputSource, RuleReads, SliceCacheOutcome, TailSplit,
    WeakSlicePlan,
};
use crate::bind::concepts::classification::service::BindingClassifier;
use crate::bind::concepts::classification::types::ClassifiedBindings;
use crate::bind::concepts::merge::service::{
    BindingPublisher, PublishedEntry, bindings_eligible_for_slice_plan, build_slice_workers,
    lookup_slice_cache, record_slice_cache, relation_index, remap_slice_plan,
    slice_plan_fingerprint, try_reuse_shared_plan, words_match_seed,
};
use crate::bind::concepts::merge::types::{
    MergedBuild, SeedMatch, SliceCacheHit, SlicePlanEligibility, SliceWorkers,
};
use crate::load::service::materialize_plan_for_workers;
use crate::load::types::{
    CompactCatalog, Programs, ProgramsCount, ProgramsOutcome, ProgramsPoint, RuleRefusal,
    SharedLoadedPlan,
};
use instrumentation::Instruments;
use ryo_operators::{PlanNodeId, Prepare, PreparedProgram, RelationInput, RuleOrdinal, StepNumber};
use ryo_plan::{
    lower::interface::LowerServicePort,
    lower::types::{BindingNumber, StepNodes, WorkerRule},
    partition::types::RuleCut,
};
use ryo_relations::catalog::interface::Catalog;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Collaborator environment injected into [`BindService`].
pub trait BindEnv: Send + Sync {
    /// Plan's logical merger for combining surviving bindings into one shared graph.
    type Lower: LowerServicePort;
    /// Operators' prepare, which compiles the merged graph once for all workers.
    type Prepare: Prepare + Send;
    /// Relations' catalog for scope, tree reading, and fact form lookup.
    type Catalog: Catalog + Send + Sync;
    /// Opens writable symbol layers with the worker kit.
    type Dictionaries: ryo_symbols::intern::interface::InternServicePort<Instruments = Self::Instruments>;
    /// The measuring adapter.
    type Instruments: Instruments;
}

/// Concrete [`Bind`] service holding its injected collaborators.
#[derive(Debug)]
pub struct BindService<E: BindEnv> {
    /// Plan lowering/merging collaborator.
    lower: E::Lower,
    /// Operators preparation collaborator.
    prepare: E::Prepare,
    /// Classifies file steps before the surviving workers are merged.
    classifier: BindingClassifier<E::Catalog, E::Instruments, E::Dictionaries>,
    /// Publishes the outcomes of merged preparation.
    publisher: BindingPublisher<E::Instruments>,
    /// Opens independent symbol suffixes for binding.
    dictionaries: E::Dictionaries,
    /// Measuring adapter.
    instruments: E::Instruments,
    /// Weak cache of active loads' `FileSlice` prepared graphs shared across sibling language groups.
    slice_cache: Mutex<Vec<WeakSlicePlan>>,
}

impl<E: BindEnv> BindService<E> {
    /// Receives the dependencies used to merge, prepare, classify, and measure a bind.
    #[must_use = "Constructing BindService has no effect unless Bind::bind is called."]
    pub fn new(
        lower: E::Lower,
        prepare: E::Prepare,
        catalog: E::Catalog,
        dictionaries: E::Dictionaries,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            lower,
            prepare,
            classifier: BindingClassifier::new(catalog, dictionaries.clone(), instruments.clone()),
            dictionaries,
            publisher: BindingPublisher::new(instruments.clone()),
            instruments,
            slice_cache: Mutex::new(Vec::new()),
        }
    }

    /// Lower and prepare a merged graph when the load-time shared plan cannot be reused.
    fn build_merged_program(
        &self,
        compact: &CompactCatalog,
        merge_rules: &[WorkerRule],
        kind_words: &[ryo_table::table::types::CellWord],
        words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> MergedBuild {
        let temp_plan = materialize_plan_for_workers(compact, merge_rules);
        let (owned_logical, step_nodes) =
            self.lower
                .logical(&temp_plan, merge_rules, |logical, step_nodes| {
                    (
                        ryo_operators::prepare::service::capture_logical(logical),
                        step_nodes,
                    )
                });
        drop(temp_plan);
        let lists = ryo_operators::prepare::service::borrow_owned_lists(&owned_logical);
        let logical =
            ryo_operators::prepare::service::build_borrowed_logical(&owned_logical, &lists);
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
            dense_ordinals: None,
            slice_plan: None,
        }
    }

    /// Reuses or builds once a load-wide `SharedSlicePlan` when surviving bindings are eligible
    /// for shared-plan reuse except for `BindingSlice::FileSlice` scope promotion.
    fn try_reuse_or_build_slice_plan(
        &self,
        programs: &Programs,
        compact: &CompactCatalog,
        merge_rules: &[WorkerRule],
        words: &ryo_symbols::intern::types::Dictionary,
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
        if bindings_eligible_for_slice_plan(programs, shared, merge_rules)
            != SlicePlanEligibility::Eligible
        {
            return None;
        }

        let fingerprint = slice_plan_fingerprint(programs, compact, shared);
        let cached = {
            let mut guard = self
                .slice_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            lookup_slice_cache(&mut guard, fingerprint)
        };
        match cached {
            SliceCacheHit::Shared(slice_plan) => return remap_slice_plan(slice_plan, merge_rules),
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

        let mut slice_dict = self.dictionaries.seeded(&programs.as_ref().symbols);
        let seed_count = ryo_symbols::lookup::types::TextCount::from(&slice_dict);
        let built = self.build_merged_program(compact, &slice_workers, &[], &mut slice_dict);
        if ryo_symbols::lookup::types::TextCount::from(&slice_dict) != seed_count {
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

impl<E: BindEnv> Bind for BindService<E> {
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> BoundPrograms {
        let bind_start = self.instruments.enter(ProgramsPoint::Bind.into());
        let ClassifiedBindings {
            accum,
            slots,
            attempts,
            merge_rules,
        } = self.classifier.classify_bindings(programs, &request, words);

        let kind_words = match request.language {
            BindLanguage::Claimed(_) => request.kind_words,
            BindLanguage::Unclaimed => &[],
        };
        let build = if let Some(reused) = try_reuse_shared_plan(programs, &merge_rules, words) {
            reused
        } else if let Some(compact) = accum.merge_plan
            && let Some(reused_slice) =
                self.try_reuse_or_build_slice_plan(programs, compact, &merge_rules, words)
        {
            reused_slice
        } else {
            match accum.merge_plan {
                Some(compact) if !merge_rules.is_empty() => {
                    self.build_merged_program(compact, &merge_rules, kind_words, words)
                }
                _ => MergedBuild {
                    prepared: Ok(Arc::new(PreparedProgram::default())),
                    nodes: ryo_plan::lower::service::step_nodes(BTreeMap::new()),
                    dense_ordinals: None,
                    slice_plan: None,
                },
            }
        };

        let published = self.publisher.publish_entries(slots, attempts, &build);
        for item in &published {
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
                .iter()
                .filter(|item| item.entry.result.is_ok())
                .count(),
        );
        let final_plan = match (build.prepared, build.slice_plan) {
            (Ok(_), Some(slice_plan)) => BoundPlan::SharedSlice(slice_plan),
            (Ok(plan), None) => BoundPlan::Direct(plan),
            (Err(_), _) => BoundPlan::Direct(Arc::new(PreparedProgram::default())),
        };
        let bound = bound_programs_shared(final_plan, build.nodes, accum.inputs, published);
        self.instruments.leave(
            bind_start,
            &ProgramsCount::rows(Count::from(request.bindings.len()), accepted_count),
        );
        bound
    }
}

/// Owns the merged graph, binding step map, input classifications, and ordered binding outcomes.
#[must_use = "Keep the constructed BoundPrograms value for workers and screen to read."]
pub fn bound_programs(
    plan: PreparedProgram,
    nodes: StepNodes,
    inputs: Vec<InputSource>,
    bindings: Vec<BindEntry>,
) -> BoundPrograms {
    let published = bindings
        .into_iter()
        .map(|entry| PublishedEntry {
            entry,
            tail_split: None,
        })
        .collect();
    bound_programs_shared(BoundPlan::Direct(Arc::new(plan)), nodes, inputs, published)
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
                if let Some(split) = item.tail_split {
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
    BoundPrograms::from(BoundState {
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

/// Borrow the successful [`BoundRule`] recorded for a binding number.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
fn bound_rule(bound_programs: &BoundPrograms, binding: BindingNumber) -> &BoundRule {
    let state = bound_programs.as_ref();
    let position = std::ops::Index::index(&state.bound_index, &binding);
    std::ops::Index::index(&state.bound_rules, usize::from(*position))
}

/// Lends the prepared merged graph shared by workers.
#[must_use = "Borrow the merged PreparedProgram to evaluate worker nodes."]
pub fn plan(bound_programs: &BoundPrograms) -> &PreparedProgram {
    match &bound_programs.as_ref().plan {
        BoundPlan::Direct(plan) => plan,
        BoundPlan::SharedSlice(shared) => &shared.plan,
    }
}

/// Effective cut for this binding, used by screen to choose roots.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
#[must_use = "Inspect the effective RuleCut to select screen roots."]
pub fn cut(bound_programs: &BoundPrograms, binding: BindingNumber) -> &RuleCut {
    &bound_rule(bound_programs, binding).cut
}

/// Maps a step of the original rule through its actual binding.
#[must_use = "Use the returned PlanNodeId to address the merged graph node."]
pub fn node(
    bound_programs: &BoundPrograms,
    binding: BindingNumber,
    step: StepNumber,
) -> PlanNodeId {
    ryo_plan::lower::service::node(&bound_programs.as_ref().nodes, binding, step)
}

/// Lends a successful binding's output.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
#[must_use = "Use the returned BoundEmit to read findings from the merged graph."]
pub fn emit(bound_programs: &BoundPrograms, binding: BindingNumber) -> &BoundEmit {
    &bound_rule(bound_programs, binding).emit
}

/// Lends the binding's selected file reads or its retained refusal.
///
/// # Errors
///
/// Returns the retained [`RuleRefusal`] when this binding was refused at load or bind time.
///
/// # Panics
///
/// Panics if `binding` was not part of `bound_programs`.
pub fn reads(
    bound_programs: &BoundPrograms,
    binding: BindingNumber,
) -> Result<&RuleReads, &RuleRefusal> {
    let state = bound_programs.as_ref();
    if let Some(&position) = state.bound_index.get(&binding) {
        return Ok(&std::ops::Index::index(&state.bound_rules, usize::from(position)).reads);
    }
    Err(std::ops::Index::index(&state.refusals, &binding))
}

/// Lends the binding's gate-required versus tail-only read partition or its retained refusal.
///
/// # Errors
///
/// Returns the retained [`RuleRefusal`] when this binding was refused at load or bind time.
///
/// # Panics
///
/// Panics if `binding` was not part of `bound_programs`.
pub fn gate_reads(
    bound_programs: &BoundPrograms,
    binding: BindingNumber,
) -> Result<GateReads<'_>, &RuleRefusal> {
    let state = bound_programs.as_ref();
    if let Some(&position) = state.bound_index.get(&binding) {
        if let Ok(idx) = state
            .tail_splits
            .binary_search_by_key(&position, |split| split.position)
            && let Some(split) = state.tail_splits.get(idx)
        {
            return Ok(GateReads {
                gate_filled: &split.gate_filled,
                tail_filled: &split.tail_filled,
                gate_tree: &split.gate_tree,
                tail_tree: &split.tail_tree,
            });
        }
        let reads = &std::ops::Index::index(&state.bound_rules, usize::from(position)).reads;
        return Ok(GateReads {
            gate_filled: &reads.filled,
            tail_filled: &[],
            gate_tree: &reads.tree,
            tail_tree: &[],
        });
    }
    Err(std::ops::Index::index(&state.refusals, &binding))
}

/// Resolves an ordinary unaliased input.
#[must_use = "Inspect the returned InputSource to supply rows for this relation input."]
pub fn input(bound_programs: &BoundPrograms, input: RelationInput) -> InputSource {
    bound_programs
        .as_ref()
        .inputs
        .get(usize::from(relation_index(input)))
        .cloned()
        .unwrap_or(InputSource::Absent)
}

/// Lends the key filters for the binding's crossings.
///
/// # Panics
///
/// Panics if `binding` is unknown or was refused.
#[must_use = "Use the returned BoundCrossing slice to filter crossing rows."]
pub fn crossings(bound_programs: &BoundPrograms, binding: BindingNumber) -> &[BoundCrossing] {
    &bound_rule(bound_programs, binding).crossings
}

/// Lists successful bindings of this load ordinal in call order.
#[must_use = "Inspect the returned BindingNumber slice to visit accepted bindings."]
pub fn bindings(bound_programs: &BoundPrograms, rule: RuleOrdinal) -> &[BindingNumber] {
    bound_programs
        .as_ref()
        .by_rule
        .get(&rule)
        .map_or(&[], |list| list)
}
