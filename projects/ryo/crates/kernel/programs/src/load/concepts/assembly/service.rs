//! LowerServicePort compatible packs, classify their rules and assemble a shared prepared program.
use super::interface::AssemblyServicePort;
use super::types::{
    AssembledEntry, AssembledLoad, PreparedRuleAdmission, SharedPlanBuild, SliceRuleCoverage,
};
use crate::load::concepts::admission::interface::AdmissionServicePort;
use crate::load::concepts::admission::types::{CandidateSlot, ClassifiedCandidates};
use crate::load::concepts::catalog_parse::types::{ParsedLoad, RuleOrderEntry};
use crate::load::constants::{EMPTY_BYTES, LINK_WORDS};
use crate::load::errors::RuleRefusal;
use crate::load::types::AdmittedRecord;
use crate::load::types::CompactCatalog;
use crate::load::types::CompactPlannedRule;
use crate::load::types::LayoutUse;
use crate::load::types::LinkedLanguage;
use crate::load::types::LoadRequest;
use crate::load::types::LoadedRuleBinding;
use crate::load::types::LoadedRules;
use crate::load::types::PlanLocation;
use crate::load::types::ProgramBase;
use crate::load::types::Programs;
use crate::load::types::ProgramsOutcome;
use crate::load::types::ProgramsPoint;
use crate::load::types::ProgramsState;
use crate::load::types::RefusedRule;
use crate::load::types::RowCounts;
use crate::load::types::SharedLoadedPlan;
use crate::load::types::SharedPrograms;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::DeclaredShape;
use ryo_plan::lower::types::LogicalInputs;
use ryo_plan::lower::types::LowerRequest;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::partition::types::Crossing;
use ryo_plan::partition::types::Cut;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::RelationName;
use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_relations::terms::types::DeclaredTerm;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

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
                    let mapped = nodes[(binding, crossing.step)];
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

/// Merge linked language declarations by name, dropping names whose shapes disagree.
fn merge_declared_shapes(languages: &[LinkedLanguage]) -> Vec<DeclaredShape> {
    let mut merged: Vec<DeclaredShape> = Vec::new();
    let mut by_name: HashMap<&RelationName, Count> = HashMap::new();
    let mut conflicted: HashSet<&RelationName> = HashSet::new();
    for language in languages {
        for declared in &language.declares {
            if conflicted.contains(&declared.name) {
                continue;
            }
            if let Some(&position) = by_name.get(&declared.name) {
                if let Some(existing) = merged.get(usize::from(position))
                    && existing.shape != declared.shape
                {
                    let _inserted = conflicted.insert(&declared.name);
                }
            } else {
                let position = Count::from(merged.len());
                let _prev = by_name.insert(&declared.name, position);
                merged.push(declared.clone());
            }
        }
    }
    if !conflicted.is_empty() {
        merged.retain(|declared| !conflicted.contains(&declared.name));
    }
    merged
}

/// Prepared graph and node map shared across the admitted rules in a batch.
#[derive(Clone, Copy)]
struct SharedGraph<'a> {
    /// Graph shared by all workers.
    plan: &'a Arc<PreparedProgram>,
    /// Per-binding mapping from plan steps to shared graph nodes.
    nodes: &'a StepNodes,
}

/// Builds one program pool for a collection of parsed packs.
#[derive(Debug)]
pub(super) struct AssemblyService<L, G, P, T, D, A, I> {
    /// Opens a dictionary for each assembly.
    dictionaries: D,
    /// Shared lowering service used for both catalog and worker plans.
    lower: L,
    /// Capture merged logical programs before releasing the source plan.
    logical: G,
    /// Binds the merged logical program.
    prepare: P,
    /// Seeds the load dictionary.
    terms: T,
    /// Classifies rules for the shared batch in request order.
    admission: A,
    /// Receives the loader's measurements.
    instruments: I,
}
impl<
    L: LowerServicePort,
    G: LogicalProgramServicePort + Send + Sync,
    P: Prepare + Send,
    T: Terms + Send + Sync,
    D: Dictionaries<Instruments = I>,
    A: AdmissionServicePort,
    I: Instruments,
> AssemblyService<L, G, P, T, D, A, I>
{
    /// Construct the assembly owner when the application creates a loader.
    pub(super) fn new(
        lower: L,
        logical: G,
        prepare: P,
        terms: T,
        dictionaries: D,
        admission: A,
        instruments: I,
    ) -> Self {
        Self {
            dictionaries,
            lower,
            logical,
            prepare,
            terms,
            admission,
            instruments,
        }
    }

    /// Seed the load dictionary with ordinary empty, link words, declared terms, and the absent sentinel.
    fn seed_dictionary(
        &self,
        dictionary: &mut Dictionary,
        declared_terms: impl Iterator<Item = DeclaredTerm>,
    ) -> TextId {
        let _empty = self
            .dictionaries
            .intern(dictionary, TextBytes::from(EMPTY_BYTES));
        for word in LINK_WORDS {
            let _link = self.dictionaries.intern(dictionary, TextBytes::from(word));
        }
        for term in declared_terms {
            let spelling: &str = term.text.into();
            let _word = self
                .dictionaries
                .intern(dictionary, TextBytes::from(spelling.as_bytes()));
        }
        self.dictionaries
            .reserve(dictionary, TextBytes::from(EMPTY_BYTES))
    }

    /// Derive per-rule bases, hosted declarations, admission, coverage, remapped emit, and remapped
    /// cut for one rule sharing `shared_plan`.
    fn admit_shared_rule(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        emit_info: &PlanEmit,
        hosted_declarations: &[HostedRelation],
        graph: SharedGraph<'_>,
        binding: BindingNumber,
    ) -> PreparedRuleAdmission {
        let SharedGraph {
            plan: shared_plan,
            nodes,
        } = graph;
        let mut rule_bases = Vec::new();
        let mut rule_hosted = Vec::new();
        for (step_index, &pool_idx) in planned.step_indices.iter().enumerate() {
            if let Some(OperatorCall::Base(input)) = catalog.step_pool.get(usize::from(pool_idx))
                && let Some(relation) = catalog
                    .relations
                    .get(usize::try_from(u32::from(*input)).unwrap_or(usize::MAX))
            {
                let node = nodes[(binding, StepNumber::from(step_index))];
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

        let rule_admission =
            self.admission
                .compute_admission(catalog, planned, &rule_hosted, hosted_declarations);
        let mut coverages = vec![SliceRuleCoverage {
            slice: BindingSlice::Ordinary,
            coverage: self
                .admission
                .compute_coverage(catalog, planned, emit_info, &planned.scopes),
        }];
        if rule_admission.layout == LayoutUse::Proved
            && let RuleSlice::Sliced(slice) = &planned.slice
        {
            coverages.push(SliceRuleCoverage {
                slice: BindingSlice::FileSlice,
                coverage: self.admission.compute_coverage(
                    catalog,
                    planned,
                    emit_info,
                    &slice.steps,
                ),
            });
        }

        let mapped_emit_node = nodes[(binding, emit_info.step)];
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

    /// Resolve one classified [`CandidateSlot`] against the shared prepared graph and partial faults.
    fn resolve_candidate_slot(
        &self,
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
                                Ok(self.admit_shared_rule(
                                    catalog,
                                    planned,
                                    emit_info,
                                    hosted_declarations,
                                    SharedGraph {
                                        plan: shared_plan,
                                        nodes: &build.nodes,
                                    },
                                    BindingNumber(dense),
                                ))
                            }
                        }
                        (Ok(_), RuleEmit::Unwritten) => {
                            Err(RuleRefusal::Plan(PlanError::MissingEmit))
                        }
                    },
                    _ => Err(RuleRefusal::Plan(PlanError::MissingEmit)),
                };
                AssembledEntry { rule, result }
            }
        }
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
        let mut dictionary = self.dictionaries.layer(&FrozenDictionary::default());
        let absent = self.seed_dictionary(&mut dictionary, self.terms.declared_terms());
        let ClassifiedCandidates { slots, workers } =
            self.admission
                .classify_load_candidates(&plan, order, pre_refused);
        // Snapshot the merged LogicalProgram first, then immediately compact `plan` (deduplicating
        // all per-rule OperatorCall vectors) so `Prepare::prepare` runs without 35+ MB of duplicate
        // per-rule plan steps live on the heap simultaneously.
        let captured = if workers.is_empty() {
            None
        } else {
            let prepared = self.lower.logical(&plan, &workers);
            let owned = {
                let inputs = LogicalInputs::from(&prepared);
                let borrowed = self.lower.program(&inputs);
                self.logical.capture_logical(&borrowed)
            };
            Some((owned, StepNodes::from(prepared)))
        };
        let compact = CompactCatalog::from(plan);
        let shared_build = captured.map(|(owned_logical, nodes)| {
            let lists = self.logical.borrow_owned_lists(&owned_logical);
            let logical = self.logical.build_borrowed_logical(&owned_logical, &lists);
            let prepared = self.prepare.prepare(&logical, &[], &mut dictionary);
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
            for fault in PreparedOverview::from(shared_plan.as_ref()).refused {
                let _entry = refused_by_dense
                    .entry(fault.rule)
                    .or_insert_with(|| fault.fault.clone());
            }
        }

        let mut entries = Vec::with_capacity(slots.len());
        let mut refused = Vec::new();
        for slot in slots {
            let entry = self.resolve_candidate_slot(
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

        let frozen = self.dictionaries.freeze(dictionary);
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
                        LoadedRuleBinding {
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
            absent,
            catalogs,
            entries,
            refused,
            shared_build: reusable_build,
        }
    }
}
impl<
    L: LowerServicePort,
    G: LogicalProgramServicePort + Send + Sync,
    P: Prepare + Send,
    T: Terms + Send + Sync,
    D: Dictionaries<Instruments = I>,
    A: AdmissionServicePort,
    I: Instruments,
> AssemblyServicePort for AssemblyService<L, G, P, T, D, A, I>
{
    /// Lower the parsed packs and materialize the admitted rule pool.
    fn build(&self, request: &LoadRequest<'_>, parsed: ParsedLoad) -> LoadedRules {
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
            .leave(lower_start, &RowCounts::from((pack_count, planned_count)).0);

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
            &RowCounts::from((planned_count, accepted_count)).0,
        );

        loaded
    }
}

/// Construct [`Programs`] from shared-plan assembly entries produced by `LoadServicePort::load`.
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
