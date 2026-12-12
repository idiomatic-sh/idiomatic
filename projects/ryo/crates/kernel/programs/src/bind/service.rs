//! Owner-side binding service, `BoundPrograms` constructor, and read-only selectors.

use super::interface::Bind;
use super::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundPrograms, BoundRule,
    BoundState, GateReads, InputSource, RuleReads, TailSplit,
};
use crate::bind::concepts::classification::service::{
    BaseScanAction, CatalogBaseSpec, NeedState, StepScan, classify_catalog_base,
    classify_step_reach_into, collect_tail_tree_needs, collect_tree_flags, new_step_scan,
    scan_non_catalog_base_step,
};
use crate::bind::concepts::classification::types::{
    BindAccum, BindStepReach, CatalogFacts, PreparedAttempt, TailTreeSplit,
};
use crate::bind::concepts::merge::service::{
    PublishedEntry, effective_cut, intern_crossings, publish_entries, relation_index, step_phase,
};
use crate::bind::concepts::merge::types::{BindingSlot, MergedBuild, StepPhase};
use crate::load::service::{
    PlannedEntry, compact_step_call, load_refusal, materialize_plan_for_workers, planned_rule,
};
use crate::load::types::{
    CompactCatalog, CompactPlannedRule, Programs, ProgramsCount, ProgramsOutcome, ProgramsPoint,
    RuleRefusal, SharedLoadedPlan,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_operators::{
    OperatorCall, PlanNodeId, Prepare, PreparedProgram, RelationInput, RuleOrdinal, StepNumber,
};
use ryo_plan::{
    BindingNumber, BindingSlice, Lower, RelationSource, RuleCut, RuleEmit, RuleSlice, StepNodes,
    WorkerRule,
};
use ryo_relations::{Catalog, RowScope};
use ryo_symbols::{FrozenDictionary, Intern, Lookup, TextId};
use ryo_table::Count;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Collaborator environment injected into [`BindService`].
pub trait BindEnv: Send + Sync {
    /// Plan's logical merger for combining surviving bindings into one shared graph.
    type Lower: Lower;
    /// Operators' prepare, which compiles the merged graph once for all workers.
    type Prepare: Prepare + Send;
    /// Relations' catalog for scope, tree reading, and fact form lookup.
    type Catalog: Catalog + Send + Sync;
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
    /// Relations catalog collaborator.
    catalog: E::Catalog,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E: BindEnv> BindService<E> {
    /// Receives the dependencies used to merge, prepare, classify, and measure a bind.
    #[must_use = "Constructing BindService has no effect unless Bind::bind is called."]
    pub fn new(
        lower: E::Lower,
        prepare: E::Prepare,
        catalog: E::Catalog,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            lower,
            prepare,
            catalog,
            instruments,
        }
    }

    /// Look up catalog facts for one built-in relation via `&self.catalog`.
    fn catalog_facts(&self, relation: ryo_relations::Relation) -> CatalogFacts {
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
            return Err(RuleRefusal::Plan(ryo_plan::PlanError::MissingEmit));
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
        words: &mut impl Intern,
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
            return Err(RuleRefusal::Plan(ryo_plan::PlanError::MissingEmit));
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
        let crossings = intern_crossings(&cut, words);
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
    /// Lower and prepare a merged graph when the load-time shared plan cannot be reused.
    fn build_merged_program(
        &self,
        compact: &CompactCatalog,
        merge_rules: &[WorkerRule],
        kind_words: &[ryo_table::CellWord],
        words: &mut impl Intern,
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
        }
    }
}

/// Build `rows_in` and `rows_out` measurement counts.
fn row_counts(input: Count, output: Count) -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: ProgramsCount::RowsIn.into(),
            value: CountAmount::from(u64::try_from(usize::from(input)).unwrap_or(u64::MAX)),
        },
        MeasurementCount {
            name: ProgramsCount::RowsOut.into(),
            value: CountAmount::from(u64::try_from(usize::from(output)).unwrap_or(u64::MAX)),
        },
    ]
}

impl<E: BindEnv> Bind for BindService<E> {
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut impl Intern,
    ) -> BoundPrograms {
        let bind_start = self.instruments.enter(ProgramsPoint::Bind.into());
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
            match self.classify_binding(programs, worker, request.language, words, &mut accum) {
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

        let kind_words = match request.language {
            BindLanguage::Claimed(_) => request.kind_words,
            BindLanguage::Unclaimed => &[],
        };
        let build = if let Some(reused) = try_reuse_shared_plan(programs, &merge_rules, words) {
            reused
        } else {
            match accum.merge_plan {
                Some(compact) if !merge_rules.is_empty() => {
                    self.build_merged_program(compact, &merge_rules, kind_words, words)
                }
                _ => MergedBuild {
                    prepared: Ok(Arc::new(PreparedProgram::default())),
                    nodes: ryo_plan::lower::service::step_nodes(BTreeMap::new()),
                    dense_ordinals: None,
                },
            }
        };

        let published = publish_entries(
            slots,
            attempts,
            &build.prepared,
            &build.nodes,
            build.dense_ordinals.as_deref(),
        );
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
        let final_plan = build
            .prepared
            .unwrap_or_else(|_| Arc::new(PreparedProgram::default()));
        let bound = bound_programs_shared(final_plan, build.nodes, accum.inputs, published);
        self.instruments.leave(
            bind_start,
            &row_counts(Count::from(request.bindings.len()), accepted_count),
        );
        bound
    }
}

/// Whether a worker dictionary preserves the load-time seed prefix.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeedMatch {
    /// All load-time seed words match in place.
    Matches,
    /// The worker dictionary diverges from the load-time seed.
    Differs,
}

/// Checks in O(1) without mutating `words` whether `words` was seeded from `seed`.
fn words_match_seed(seed: &FrozenDictionary, words: &impl Lookup) -> SeedMatch {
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

/// Reuses `LoadService`'s shared `PreparedProgram` via `Arc::clone` when every surviving binding
/// uses an ordinary unparameterized slice over a distinct load-admitted rule and shares the load dictionary.
fn try_reuse_shared_plan(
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
        if !slice_matches {
            return None;
        }
        if !worker.given.is_empty() {
            let entry = planned_rule(programs, worker.rule)?;
            let touches_given = entry.rule.step_indices.iter().any(|&pool_idx| {
                matches!(
                    compact_step_call(entry.plan, pool_idx),
                    Some(OperatorCall::Base(rel))
                        if worker.given.iter().any(|given| given.relation == *rel)
                )
            });
            if touches_given {
                return None;
            }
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
    })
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
    bound_programs_shared(Arc::new(plan), nodes, inputs, published)
}

/// Internal constructor accepting a shared `Arc<PreparedProgram>` and optional sparse gate-vs-tail splits.
fn bound_programs_shared(
    plan: Arc<PreparedProgram>,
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
    &bound_programs.as_ref().plan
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
