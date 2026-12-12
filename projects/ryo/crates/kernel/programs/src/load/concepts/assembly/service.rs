//! Lower compatible packs, classify their rules and assemble a shared prepared program.

use super::types::{
    AssembledEntry, AssembledLoad, CandidateSlot, ClassifiedCandidates, PreparedRuleAdmission,
    SharedPlanBuild, SliceRuleCoverage,
};
use crate::load::concepts::admission::service::{
    compute_admission, compute_coverage, relation_index, step_call,
};
use crate::load::concepts::catalog_parse::service::merge_declared_shapes;
use crate::load::concepts::catalog_parse::types::{ParsedLoad, RuleOrderEntry};
use crate::load::constants::{EMPTY_BYTES, LINK_WORDS};
use crate::load::types::{
    AdmittedRecord, CompactCatalog, CompactPlannedRule, LayoutUse, LoadRequest, LoadedRules,
    PlanLocation, PoolStepIndex, ProgramBase, Programs, ProgramsCount, ProgramsOutcome,
    ProgramsPoint, ProgramsState, RefusedRule, RuleRefusal, SharedLoadedPlan, SharedPrograms,
};
use ryo_operators::{
    OperatorCall, OperatorFault, PlanNodeId, Prepare, PreparedProgram, RuleOrdinal, StepNumber,
};
use ryo_plan::{
    BindingNumber, BindingSlice, Crossing, Cut, Lower, LowerRequest, Plan, PlanEmit, PlanError,
    PlannedRule, RelationSource, RuleCut, RuleEmit, RuleRole, RuleSlice, StepNodes, WorkerRule,
};
use ryo_relations::{DeclaredTerm, HostedRelation, KindVocabularies, Terms};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, TextBytes, TextId};
use ryo_table::Count;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Seeded load dictionary and its reserved empty-spelling absent sentinel.
pub(crate) struct SeededWords {
    /// Writable load dictionary ready for shared-plan preparation.
    pub dictionary: Dictionary,
    /// Reserved empty-spelling NULL identity.
    pub absent: TextId,
}

/// Seed the load dictionary with ordinary empty, link words, declared terms, and the absent sentinel.
pub(crate) fn seed_dictionary(declared_terms: impl Iterator<Item = DeclaredTerm>) -> SeededWords {
    let mut dictionary = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _empty = dictionary.intern(TextBytes::from(EMPTY_BYTES));
    for word in LINK_WORDS {
        let _link = dictionary.intern(TextBytes::from(word));
    }
    for term in declared_terms {
        let spelling: &str = term.text.into();
        let _word = dictionary.intern(TextBytes::from(spelling.as_bytes()));
    }
    let absent = dictionary.reserve(TextBytes::from(EMPTY_BYTES));
    SeededWords { dictionary, absent }
}

/// Build the worker descriptor used to include a rule in the load's shared prepared graph.
pub(crate) fn shared_plan_worker(rule: RuleOrdinal, binding: BindingNumber) -> WorkerRule {
    WorkerRule {
        rule,
        given: Vec::new(),
        binding,
        slice: BindingSlice::Ordinary,
    }
}

/// Convert a prepared graph [`PlanNodeId`] into a [`StepNumber`] index for `PlanEmit` and `Crossing`.
fn node_to_step(node: PlanNodeId) -> StepNumber {
    StepNumber::from(usize::try_from(u32::from(node)).unwrap_or(usize::MAX))
}

/// Remap split crossing step addresses from rule-local steps into the shared prepared graph.
fn remap_cut(cut: &RuleCut, nodes: &StepNodes, binding: BindingNumber) -> RuleCut {
    match cut {
        RuleCut::FileLocal => RuleCut::FileLocal,
        RuleCut::ProjectOnly => RuleCut::ProjectOnly,
        RuleCut::Split(split) => RuleCut::Split(Cut {
            steps: split.steps.clone(),
            crossing: split
                .crossing
                .iter()
                .map(|crossing| {
                    let mapped = ryo_plan::lower::service::node(nodes, binding, crossing.step);
                    Crossing {
                        step: node_to_step(mapped),
                        columns: crossing.columns.clone(),
                        keys: crossing.keys.clone(),
                        bound: crossing.bound.clone(),
                        subject: crossing.subject,
                        shape: crossing.shape.clone(),
                    }
                })
                .collect(),
            emit: split.emit,
        }),
    }
}

/// Deduplicate all per-rule `OperatorCall` vectors in `plan` into a shared pool, freeing duplicate
/// call storage while keeping lossless on-demand reconstruction for fallback `Bind::bind` calls.
pub(crate) fn compact_plan(plan: Plan) -> CompactCatalog {
    let mut step_pool: Vec<OperatorCall> = Vec::new();
    let mut pool_index: HashMap<OperatorCall, PoolStepIndex> = HashMap::new();
    let mut compact_rules = Vec::with_capacity(plan.rules.len());
    for planned in plan.rules {
        let mut indices = Vec::with_capacity(planned.steps.len());
        for call in planned.steps {
            let id = if let Some(&existing) = pool_index.get(&call) {
                existing
            } else {
                let next_id = PoolStepIndex(u32::try_from(step_pool.len()).unwrap_or(u32::MAX));
                let _prev = pool_index.insert(call.clone(), next_id);
                step_pool.push(call);
                next_id
            };
            indices.push(id);
        }
        compact_rules.push(CompactPlannedRule {
            rule: planned.rule,
            step_indices: indices.into_boxed_slice(),
            emit: planned.emit,
            cut: planned.cut,
            slice: planned.slice,
            scopes: planned.scopes,
        });
    }
    step_pool.shrink_to_fit();
    CompactCatalog {
        relations: plan.relations,
        step_pool,
        rules: compact_rules,
        unplanned: plan.unplanned,
        indices: plan.indices,
    }
}

/// Reconstruct a temporary [`Plan`] containing only the rules referenced by `workers` so fallback
/// `Lower::logical` calls run without keeping all rule steps expanded in memory.
pub(crate) fn materialize_plan_for_workers(
    catalog: &CompactCatalog,
    workers: &[WorkerRule],
) -> Plan {
    let mut rules = Vec::with_capacity(workers.len());
    let mut indices = HashMap::with_capacity(workers.len());
    for worker in workers {
        if indices.contains_key(&worker.rule) {
            continue;
        }
        let Some(&plan_pos) = catalog.indices.get(&worker.rule) else {
            continue;
        };
        let Some(compact_rule) = catalog.rules.get(usize::from(plan_pos)) else {
            continue;
        };
        let mut steps = Vec::with_capacity(compact_rule.step_indices.len());
        for &pool_idx in &compact_rule.step_indices {
            if let Some(call) = step_call(catalog, pool_idx) {
                steps.push(call.clone());
            }
        }
        let next_pos = Count::from(rules.len());
        let _prev = indices.insert(compact_rule.rule, next_pos);
        rules.push(PlannedRule {
            rule: compact_rule.rule,
            steps,
            emit: compact_rule.emit.clone(),
            cut: compact_rule.cut.clone(),
            slice: compact_rule.slice.clone(),
            scopes: compact_rule.scopes.clone(),
        });
    }
    Plan {
        relations: catalog.relations.clone(),
        rules,
        unplanned: catalog.unplanned.clone(),
        indices,
    }
}

/// Derive per-rule bases, hosted declarations, admission, coverage, remapped emit, and remapped
/// cut for one rule sharing `shared_plan`.
pub(crate) fn admit_shared_rule(
    catalog: &CompactCatalog,
    planned: &CompactPlannedRule,
    emit_info: &PlanEmit,
    hosted_declarations: &[HostedRelation],
    shared_plan: &Arc<PreparedProgram>,
    nodes: &StepNodes,
    binding: BindingNumber,
) -> PreparedRuleAdmission {
    let mut rule_bases = Vec::new();
    let mut rule_hosted = Vec::new();
    for (step_index, &pool_idx) in planned.step_indices.iter().enumerate() {
        if let Some(OperatorCall::Base(input)) = step_call(catalog, pool_idx)
            && let Some(relation) = catalog.relations.get(usize::from(relation_index(*input)))
        {
            let node = ryo_plan::lower::service::node(nodes, binding, StepNumber::from(step_index));
            rule_bases.push(ProgramBase {
                name: relation.name.clone(),
                input: *input,
                node,
            });
            if let RelationSource::Hosted(number) = relation.source
                && !rule_hosted.contains(&number)
            {
                rule_hosted.push(number);
            }
        }
    }

    let rule_admission = compute_admission(catalog, planned, &rule_hosted, hosted_declarations);
    let mut coverages = vec![SliceRuleCoverage {
        slice: BindingSlice::Ordinary,
        coverage: compute_coverage(catalog, planned, emit_info, &planned.scopes),
    }];
    if rule_admission.layout == LayoutUse::Proved
        && let RuleSlice::Sliced(slice) = &planned.slice
    {
        coverages.push(SliceRuleCoverage {
            slice: BindingSlice::FileSlice,
            coverage: compute_coverage(catalog, planned, emit_info, &slice.steps),
        });
    }

    let mapped_emit_node = ryo_plan::lower::service::node(nodes, binding, emit_info.step);
    let mapped_emit = PlanEmit {
        step: node_to_step(mapped_emit_node),
        subject: emit_info.subject.clone(),
        key: emit_info.key.clone(),
        subject_column: emit_info.subject_column,
    };
    let mapped_cut = remap_cut(&planned.cut, nodes, binding);

    PreparedRuleAdmission {
        record: AdmittedRecord {
            plan: Arc::clone(shared_plan),
            bases: rule_bases.into_boxed_slice(),
            hosted: rule_hosted.into_boxed_slice(),
            admission: rule_admission,
            cut: Some(mapped_cut),
        },
        coverage: coverages,
        emit: mapped_emit,
    }
}

/// Partition non-observed rules in request order into pre-refused slots and shared-plan workers.
pub(crate) fn classify_load_candidates(
    plan: &Plan,
    order: &[RuleOrderEntry],
    pre_refused: &HashMap<RuleOrdinal, RuleRefusal>,
    unplanned_by_rule: &HashMap<RuleOrdinal, PlanError>,
) -> ClassifiedCandidates {
    let mut slots = Vec::with_capacity(order.len());
    let mut workers = Vec::new();
    for item in order {
        if item.role == RuleRole::Observed {
            continue;
        }
        if let Some(pre) = pre_refused.get(&item.ordinal) {
            slots.push(CandidateSlot::Refused {
                rule: item.ordinal,
                refusal: pre.clone(),
            });
        } else if let Some(reason) = unplanned_by_rule.get(&item.ordinal) {
            slots.push(CandidateSlot::Refused {
                rule: item.ordinal,
                refusal: RuleRefusal::Plan(reason.clone()),
            });
        } else if let Some(&plan_pos) = plan.indices.get(&item.ordinal)
            && let Some(planned) = plan.rules.get(usize::from(plan_pos))
        {
            match &planned.emit {
                RuleEmit::Unwritten => slots.push(CandidateSlot::Refused {
                    rule: item.ordinal,
                    refusal: RuleRefusal::Plan(PlanError::MissingEmit),
                }),
                RuleEmit::Written(_) => {
                    let dense = Count::from(workers.len());
                    workers.push(shared_plan_worker(planned.rule, BindingNumber(dense)));
                    slots.push(CandidateSlot::Ready {
                        rule: item.ordinal,
                        plan_pos,
                        dense,
                    });
                }
            }
        } else {
            slots.push(CandidateSlot::Refused {
                rule: item.ordinal,
                refusal: RuleRefusal::Plan(PlanError::MissingEmit),
            });
        }
    }
    ClassifiedCandidates { slots, workers }
}

/// Resolve one classified [`CandidateSlot`] against the shared prepared graph and partial faults.
pub(crate) fn resolve_candidate_slot(
    catalog: &CompactCatalog,
    hosted_declarations: &[HostedRelation],
    shared_build: Option<&SharedPlanBuild>,
    refused_by_dense: &HashMap<RuleOrdinal, OperatorFault>,
    slot: CandidateSlot,
) -> AssembledEntry {
    match slot {
        CandidateSlot::Refused { rule, refusal } => AssembledEntry {
            rule,
            result: Err(refusal),
        },
        CandidateSlot::Ready {
            rule,
            plan_pos,
            dense,
        } => {
            let result = match (shared_build, catalog.rules.get(usize::from(plan_pos))) {
                (Some(build), Some(planned)) => match (&build.prepared, &planned.emit) {
                    (Err(fault), _) => Err(RuleRefusal::Operator(fault.clone())),
                    (Ok(shared_plan), RuleEmit::Written(emit_info)) => {
                        let dense_ordinal = RuleOrdinal::from(
                            u32::try_from(usize::from(dense)).unwrap_or(u32::MAX),
                        );
                        if let Some(fault) = refused_by_dense.get(&dense_ordinal) {
                            Err(RuleRefusal::Operator(fault.clone()))
                        } else {
                            Ok(admit_shared_rule(
                                catalog,
                                planned,
                                emit_info,
                                hosted_declarations,
                                shared_plan,
                                &build.nodes,
                                BindingNumber(dense),
                            ))
                        }
                    }
                    (Ok(_), RuleEmit::Unwritten) => Err(RuleRefusal::Plan(PlanError::MissingEmit)),
                },
                _ => Err(RuleRefusal::Plan(PlanError::MissingEmit)),
            };
            AssembledEntry { rule, result }
        }
    }
}

/// Builds one program pool for a collection of parsed packs.
#[derive(Debug)]
pub(crate) struct LoadAssembly<L, P, T, I> {
    /// Shared lowering service used for both catalog and worker plans.
    lower: L,
    /// Binds the merged logical program.
    prepare: P,
    /// Seeds the load dictionary.
    terms: T,
    /// Receives the loader's measurements.
    instruments: I,
}
impl<L: Lower, P: Prepare, T: Terms, I: instrumentation::Instruments> LoadAssembly<L, P, T, I> {
    /// Construct the assembly owner when the application creates a loader.
    pub(crate) const fn new(lower: L, prepare: P, terms: T, instruments: I) -> Self {
        Self {
            lower,
            prepare,
            terms,
            instruments,
        }
    }

    /// Lower the parsed packs and materialize the admitted rule pool.
    pub(crate) fn build(&self, request: &LoadRequest<'_>, parsed: ParsedLoad) -> LoadedRules {
        let ParsedLoad {
            packs,
            pre_refused,
            order,
        } = parsed;
        let declared = merge_declared_shapes(request.languages);
        let kinds = KindVocabularies(
            request
                .languages
                .iter()
                .map(|language| language.vocabulary.clone())
                .collect(),
        );

        let lower_start = self.instruments.enter(ProgramsPoint::LoadLower.into());
        let pack_count = Count::from(packs.len());
        let plan = if packs.is_empty() {
            Plan {
                relations: Vec::new(),
                rules: Vec::new(),
                unplanned: Vec::new(),
                indices: HashMap::new(),
            }
        } else {
            self.lower.lower(LowerRequest {
                packs: &packs,
                hosted: request.hosted,
                declared: &declared,
                kinds: &kinds,
            })
        };
        drop(packs);
        drop(declared);
        drop(kinds);
        let planned_count = Count::from(plan.rules.len());
        self.instruments
            .leave(lower_start, &ProgramsCount::rows(pack_count, planned_count));

        let assemble_start = self.instruments.enter(ProgramsPoint::LoadAssemble.into());
        let assembled = self.assemble_load(plan, &order, &pre_refused, request.hosted);
        let built = build_programs(
            assembled.symbols,
            assembled.absent,
            assembled.catalogs,
            assembled.entries,
            assembled.shared_build,
        );
        let accepted_count = Count::from(built.as_ref().admitted.len());
        let loaded = LoadedRules {
            programs: built,
            refused: assembled.refused,
        };
        self.instruments.leave(
            assemble_start,
            &ProgramsCount::rows(planned_count, accepted_count),
        );

        loaded
    }

    /// Assemble the frozen dictionary, catalogs, shared prepared program, entries, and refusals
    /// while recording per-rule `LoadAssemble` outcomes inline.
    fn assemble_load(
        &self,
        plan: Plan,
        order: &[RuleOrderEntry],
        pre_refused: &HashMap<RuleOrdinal, RuleRefusal>,
        hosted_declarations: &[HostedRelation],
    ) -> AssembledLoad {
        let mut seeded = seed_dictionary(self.terms.declared_terms());
        let mut unplanned_by_rule: HashMap<RuleOrdinal, PlanError> = HashMap::new();
        for unplanned in &plan.unplanned {
            let _prev = unplanned_by_rule.insert(unplanned.rule, unplanned.reason.clone());
        }

        let ClassifiedCandidates { slots, workers } =
            classify_load_candidates(&plan, order, pre_refused, &unplanned_by_rule);
        // Snapshot the merged LogicalProgram first, then immediately compact `plan` (deduplicating
        // all per-rule OperatorCall vectors) so `Prepare::prepare` runs without 35+ MB of duplicate
        // per-rule plan steps live on the heap simultaneously.
        let captured = if workers.is_empty() {
            None
        } else {
            Some(self.lower.logical(&plan, &workers, |logical, nodes| {
                (
                    ryo_operators::prepare::service::capture_logical(logical),
                    nodes,
                )
            }))
        };
        let compact = compact_plan(plan);
        let shared_build = captured.map(|(owned_logical, nodes)| {
            let lists = ryo_operators::prepare::service::borrow_owned_lists(&owned_logical);
            let logical =
                ryo_operators::prepare::service::build_borrowed_logical(&owned_logical, &lists);
            let prepared = self.prepare.prepare(&logical, &[], &mut seeded.dictionary);
            drop(logical);
            drop(lists);
            drop(owned_logical);
            SharedPlanBuild {
                prepared: prepared.map(Arc::new),
                nodes,
            }
        });

        let mut refused_by_dense: HashMap<RuleOrdinal, OperatorFault> = HashMap::new();
        if let Some(build) = &shared_build
            && let Ok(shared_plan) = &build.prepared
        {
            for fault in ryo_operators::prepare::service::refused(shared_plan) {
                let _entry = refused_by_dense
                    .entry(fault.rule)
                    .or_insert_with(|| fault.fault.clone());
            }
        }

        let mut entries = Vec::with_capacity(slots.len());
        let mut refused = Vec::new();
        for slot in slots {
            let entry = resolve_candidate_slot(
                &compact,
                hosted_declarations,
                shared_build.as_ref(),
                &refused_by_dense,
                slot,
            );
            let label = if entry.result.is_ok() {
                ProgramsOutcome::Accepted.into()
            } else {
                ProgramsOutcome::Refused.into()
            };
            self.instruments
                .outcome(ProgramsPoint::LoadAssemble.into(), label);

            if let Err(refusal) = &entry.result {
                refused.push(RefusedRule {
                    rule: entry.rule,
                    refusal: refusal.clone(),
                });
            }
            entries.push(entry);
        }

        let frozen = ryo_symbols::intern::service::freeze(seeded.dictionary);
        let catalogs = vec![compact];
        let reusable_build = shared_build.and_then(|build| {
            let Ok(shared_plan) = build.prepared else {
                return None;
            };
            let mut rule_bindings = HashMap::with_capacity(workers.len());
            for (dense_idx, worker) in workers.iter().enumerate() {
                if let Ok(dense_raw) = u32::try_from(dense_idx) {
                    let _prev = rule_bindings.insert(
                        worker.rule,
                        crate::load::types::LoadedRuleBinding {
                            binding: worker.binding,
                            dense: RuleOrdinal::from(dense_raw),
                        },
                    );
                }
            }
            Some(SharedLoadedPlan {
                plan: shared_plan,
                nodes: build.nodes,
                rule_bindings,
            })
        });
        AssembledLoad {
            symbols: frozen,
            absent: seeded.absent,
            catalogs,
            entries,
            refused,
            shared_build: reusable_build,
        }
    }
}

/// Construct [`Programs`] from shared-plan assembly entries produced by `LoadService::load`.
fn build_programs(
    symbols: FrozenDictionary,
    absent: TextId,
    catalogs: Vec<CompactCatalog>,
    rules: Vec<AssembledEntry>,
    shared_build: Option<SharedLoadedPlan>,
) -> Programs {
    let mut refusals = BTreeMap::new();
    let mut admitted_index = BTreeMap::new();
    let mut admitted = Vec::new();
    let mut emit_index = BTreeMap::new();
    let mut emits = Vec::new();
    let mut ordinary_coverage = BTreeMap::new();
    let mut slice_coverage = BTreeMap::new();
    let mut coverages = Vec::new();
    let mut plan_index = BTreeMap::new();

    for (catalog_pos, catalog) in catalogs.iter().enumerate() {
        for (rule_pos, planned) in catalog.rules.iter().enumerate() {
            let _prev = plan_index.insert(
                planned.rule,
                PlanLocation {
                    catalog: Count::from(catalog_pos),
                    planned: Count::from(rule_pos),
                },
            );
            if let RuleEmit::Written(emit_info) = &planned.emit {
                let pos = Count::from(emits.len());
                emits.push(emit_info.clone());
                let _prev_emit = emit_index.insert(planned.rule, pos);
            }
        }
    }

    for entry in rules {
        match entry.result {
            Ok(mut admitted_entry) => {
                for SliceRuleCoverage {
                    slice,
                    coverage: rule_coverage,
                } in admitted_entry.coverage.drain(..)
                {
                    let cov_pos = Count::from(coverages.len());
                    coverages.push(rule_coverage);
                    match slice {
                        BindingSlice::Ordinary => {
                            let _prev = ordinary_coverage.insert(entry.rule, cov_pos);
                        }
                        BindingSlice::FileSlice => {
                            let _prev = slice_coverage.insert(entry.rule, cov_pos);
                        }
                    }
                }
                if let Some(&pos) = emit_index.get(&entry.rule)
                    && let Some(slot) = emits.get_mut(usize::from(pos))
                {
                    *slot = admitted_entry.emit;
                } else {
                    let pos = Count::from(emits.len());
                    emits.push(admitted_entry.emit);
                    let _prev_emit = emit_index.insert(entry.rule, pos);
                }
                let pos = Count::from(admitted.len());
                admitted.push(admitted_entry.record);
                let _prev = admitted_index.insert(entry.rule, pos);
            }
            Err(refusal) => {
                let _prev = refusals.insert(entry.rule, refusal);
            }
        }
    }

    Programs::from(SharedPrograms(Arc::new(ProgramsState {
        symbols,
        absent,
        catalogs,
        refusals,
        admitted_index,
        admitted,
        emit_index,
        emits,
        ordinary_coverage,
        slice_coverage,
        coverages,
        plan_index,
        shared_build,
    })))
}
