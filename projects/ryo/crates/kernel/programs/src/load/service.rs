//! Rule-group loading service, `Programs` constructor, and read-only selectors.

use super::constants::{
    ACCEPTED_NAME, LOAD_ASSEMBLE_POINT_NAME, LOAD_LOWER_POINT_NAME, LOAD_PARSE_POINT_NAME,
    LOAD_POINT_NAME, REFUSED_NAME, ROWS_IN_NAME, ROWS_OUT_NAME,
};
use super::interface::Load;
use super::types::{
    Admission, AdmittedRecord, CompactCatalog, CompactPlannedRule, LoadEntry, LoadRequest,
    LoadedRules, PlanLocation, PoolStepIndex, ProgramBase, Programs, ProgramsCount,
    ProgramsOutcome, ProgramsPoint, ProgramsState, RefusedRule, RuleCoverage, RuleRefusal,
    SharedLoadedPlan, SharedPrograms,
};
use crate::bind::constants::{BIND_POINT_NAME, BIND_RULE_POINT_NAME};
use crate::load::concepts::assembly::service::{
    classify_load_candidates, compact_plan, resolve_candidate_slot, seed_dictionary,
};
use crate::load::concepts::assembly::types::{
    AssembledEntry, AssembledLoad, ClassifiedCandidates, SharedPlanBuild, SliceRuleCoverage,
};
use crate::load::concepts::catalog_parse::service::{
    merge_declared_shapes, observed_producers, partition_pack_rules, record_parsed_rules,
};
use crate::load::concepts::catalog_parse::types::{ParsedLoad, RuleOrderEntry};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName, count_literal,
    outcome_literal, point_literal,
};
use ryo_operators::{
    HostedNumber, OperatorCall, OperatorFault, Prepare, PreparedProgram, RuleOrdinal,
};
use ryo_plan::{
    BindingSlice, Lower, LowerRequest, PackPrograms, Plan, PlanEmit, PlanError, RuleCut, RuleEmit,
    WorkerRule,
};
use ryo_relations::{HostedRelation, KindVocabularies, Terms};
use ryo_ryoql::{Parse, ParsedModules, QueryModuleCatalog, UnreadFragment};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::Count;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Collaborator environment injected into [`LoadService`].
pub trait LoadEnv: Send + Sync {
    /// RyoQL's parser: each catalog parsed once, each pack's rules parsed.
    type Parse: Parse;
    /// Plan's lowering, called once per load over every pack.
    type Lower: Lower;
    /// Operators' prepare, which prepares each rule's own plan once at load.
    type Prepare: Prepare + Send + Sync;
    /// The declared terms used to seed ordinary public words.
    type Terms: Terms + Send + Sync;
    /// The measuring adapter.
    type Instruments: Instruments;
}

/// Concrete [`Load`] service holding its injected collaborators.
#[derive(Debug)]
pub struct LoadService<E: LoadEnv> {
    /// Parser collaborator.
    parse: E::Parse,
    /// Lowering collaborator.
    lower: E::Lower,
    /// Preparation collaborator.
    prepare: E::Prepare,
    /// Declared terms collaborator.
    terms: E::Terms,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E: LoadEnv> LoadService<E> {
    /// Receives the dependencies used to parse, lower, prepare, seed, and measure a load.
    #[must_use = "Constructing LoadService has no effect unless Load::load is called."]
    pub fn new(
        parse: E::Parse,
        lower: E::Lower,
        prepare: E::Prepare,
        terms: E::Terms,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            parse,
            lower,
            prepare,
            terms,
            instruments,
        }
    }

    /// Parse each distinct catalog once and each non-blank rule once, grouping by compatible catalog.
    fn parse_packs(&self, request: &LoadRequest<'_>) -> ParsedLoad {
        let producers = observed_producers(request);
        let mut order = Vec::new();
        let mut pre_refused: HashMap<RuleOrdinal, RuleRefusal> = HashMap::new();
        let mut catalog_cache: HashMap<&QueryModuleCatalog, Result<ParsedModules, UnreadFragment>> =
            HashMap::new();
        let mut catalog_positions: HashMap<&QueryModuleCatalog, Count> = HashMap::new();
        let mut packs: Vec<PackPrograms> = Vec::new();
        let mut parsed_count = 0_usize;

        for pack in request.packs {
            for rule in pack.rules {
                order.push(RuleOrderEntry {
                    ordinal: rule.ordinal,
                    role: rule.role,
                });
            }
            if pack.rules.is_empty() {
                continue;
            }
            let fragments = if let Some(cached) = catalog_cache.get(pack.modules) {
                cached.clone()
            } else {
                let parsed = self.parse.modules(pack.modules);
                let _prev = catalog_cache.insert(pack.modules, parsed.clone());
                parsed
            };
            let parsed_modules = match fragments {
                Ok(modules) => modules,
                Err(unread) => {
                    for rule in pack.rules {
                        let _prev =
                            pre_refused.insert(rule.ordinal, RuleRefusal::Module(unread.clone()));
                    }
                    continue;
                }
            };
            let pack_index = if let Some(existing) = catalog_positions.get(pack.modules).copied() {
                existing
            } else {
                let index = Count::from(packs.len());
                packs.push(PackPrograms {
                    rules: Vec::new(),
                    fragments: parsed_modules,
                });
                let _prev = catalog_positions.insert(pack.modules, index);
                index
            };
            if let Some(target) = packs.get_mut(usize::from(pack_index)) {
                let to_parse =
                    partition_pack_rules(pack.rules, &producers, target, &mut pre_refused);
                if !to_parse.texts.is_empty() {
                    let parsed_programs = self.parse.rules(&to_parse.texts);
                    let added = record_parsed_rules(
                        &to_parse.rules,
                        parsed_programs,
                        &producers,
                        target,
                        &mut pre_refused,
                    );
                    parsed_count += usize::from(added);
                }
            }
        }
        packs.retain(|pack| !pack.rules.is_empty());
        ParsedLoad {
            packs,
            pre_refused,
            order,
            parsed_count: Count::from(parsed_count),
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

/// Borrowed catalog plan and planned rule resolved for an original load ordinal.
pub(crate) struct PlannedEntry<'a> {
    /// Owning compacted catalog plan.
    pub plan: &'a CompactCatalog,
    /// Compact planned rule inside `plan`.
    pub rule: &'a CompactPlannedRule,
}

/// Reconstruct a temporary [`Plan`] for `workers` from a [`CompactCatalog`].
pub(crate) fn materialize_plan_for_workers(
    catalog: &CompactCatalog,
    workers: &[WorkerRule],
) -> Plan {
    crate::load::concepts::assembly::service::materialize_plan_for_workers(catalog, workers)
}

/// Look up one pooled [`OperatorCall`] by its [`PoolStepIndex`].
pub(crate) fn compact_step_call(
    catalog: &CompactCatalog,
    pool_index: PoolStepIndex,
) -> Option<&OperatorCall> {
    crate::load::concepts::admission::service::step_call(catalog, pool_index)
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

impl From<ProgramsPoint> for PointName {
    fn from(point: ProgramsPoint) -> Self {
        match point {
            ProgramsPoint::Load => const { point_literal(LOAD_POINT_NAME) },
            ProgramsPoint::LoadParse => const { point_literal(LOAD_PARSE_POINT_NAME) },
            ProgramsPoint::LoadLower => const { point_literal(LOAD_LOWER_POINT_NAME) },
            ProgramsPoint::LoadAssemble => const { point_literal(LOAD_ASSEMBLE_POINT_NAME) },
            ProgramsPoint::Bind => const { point_literal(BIND_POINT_NAME) },
            ProgramsPoint::BindRule => const { point_literal(BIND_RULE_POINT_NAME) },
        }
    }
}

impl From<ProgramsCount> for CountName {
    fn from(count: ProgramsCount) -> Self {
        match count {
            ProgramsCount::RowsIn => const { count_literal(ROWS_IN_NAME) },
            ProgramsCount::RowsOut => const { count_literal(ROWS_OUT_NAME) },
        }
    }
}

impl From<ProgramsOutcome> for OutcomeName {
    fn from(outcome: ProgramsOutcome) -> Self {
        match outcome {
            ProgramsOutcome::Accepted => const { outcome_literal(ACCEPTED_NAME) },
            ProgramsOutcome::Refused => const { outcome_literal(REFUSED_NAME) },
        }
    }
}

impl<E: LoadEnv> Load for LoadService<E> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let load_start = self.instruments.enter(ProgramsPoint::Load.into());
        let total_rules: usize = request.packs.iter().map(|pack| pack.rules.len()).sum();

        let parse_start = self.instruments.enter(ProgramsPoint::LoadParse.into());
        let ParsedLoad {
            packs,
            pre_refused,
            order,
            parsed_count,
        } = self.parse_packs(&request);
        self.instruments.leave(
            parse_start,
            &row_counts(Count::from(total_rules), parsed_count),
        );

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
            .leave(lower_start, &row_counts(pack_count, planned_count));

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
        self.instruments
            .leave(assemble_start, &row_counts(planned_count, accepted_count));

        self.instruments.leave(
            load_start,
            &row_counts(Count::from(total_rules), accepted_count),
        );
        loaded
    }
}

/// Construct [`Programs`] from shared-plan assembly entries produced by [`LoadService::load`].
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

/// Owns the seed, its reserved absent word, lowered catalogs, and ordered rule outcomes.
#[must_use = "Keep the constructed Programs value to read prepared rules and pass it to Bind::bind."]
pub fn programs(
    symbols: FrozenDictionary,
    absent: TextId,
    catalogs: Vec<Plan>,
    rules: Vec<LoadEntry>,
) -> Programs {
    let catalogs: Vec<CompactCatalog> = catalogs.into_iter().map(compact_plan).collect();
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
            Ok(mut admitted_rule) => {
                for (slice, rule_coverage) in admitted_rule.coverage.drain(..) {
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
                let pos = Count::from(admitted.len());
                admitted.push(AdmittedRecord {
                    plan: Arc::new(admitted_rule.plan),
                    bases: admitted_rule.bases,
                    hosted: admitted_rule.hosted,
                    admission: admitted_rule.admission,
                    cut: None,
                });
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
        shared_build: None,
    })))
}

/// Borrow the planned rule and its owning catalog plan for an original load ordinal.
pub(crate) fn planned_rule(programs: &Programs, rule: RuleOrdinal) -> Option<PlannedEntry<'_>> {
    let state = programs.as_ref();
    let location = state.plan_index.get(&rule)?;
    let catalog = state.catalogs.get(usize::from(location.catalog))?;
    let planned = catalog.rules.get(usize::from(location.planned))?;
    Some(PlannedEntry {
        plan: catalog,
        rule: planned,
    })
}

/// Borrow any load-time refusal recorded for an original load ordinal.
pub(crate) fn load_refusal(programs: &Programs, rule: RuleOrdinal) -> Option<&RuleRefusal> {
    programs.as_ref().refusals.get(&rule)
}

/// Borrow the admitted rule data for an admitted ordinal.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
fn admitted_rule(programs: &Programs, rule: RuleOrdinal) -> &AdmittedRecord {
    let state = programs.as_ref();
    let position = std::ops::Index::index(&state.admitted_index, &rule);
    std::ops::Index::index(&state.admitted, usize::from(*position))
}

/// Lends the frozen load dictionary that workers seed from.
#[must_use = "Seed worker dictionaries or resolve interned words from this FrozenDictionary."]
pub fn symbols(programs: &Programs) -> &FrozenDictionary {
    &programs.as_ref().symbols
}

/// Returns the reserved absent word preserved in every worker seed.
#[must_use = "Use the absent TextId as the reserved NULL sentinel during evaluation."]
pub fn absent_word(programs: &Programs) -> TextId {
    programs.as_ref().absent
}

/// Lends the rule's own prepared graph prepared against the load dictionary.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Borrow the PreparedProgram to evaluate or inspect this rule's own plan."]
pub fn plan(programs: &Programs, rule: RuleOrdinal) -> &PreparedProgram {
    &admitted_rule(programs, rule).plan
}

/// Lends the rule's lowered base occurrences for closed execution to select relations and seed inputs.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Inspect the returned ProgramBase slice to seed closed-phase base nodes."]
pub fn bases(programs: &Programs, rule: RuleOrdinal) -> &[ProgramBase] {
    &admitted_rule(programs, rule).bases
}

/// Lends the rule's referenced host declaration indices.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Inspect the referenced HostedNumber slice to attach caller tables."]
pub fn hosted(programs: &Programs, rule: RuleOrdinal) -> &[HostedNumber] {
    &admitted_rule(programs, rule).hosted
}

/// Lends the rule's load-time admission flags.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Use the returned Admission flags to select the execution path."]
pub fn admission(programs: &Programs, rule: RuleOrdinal) -> &Admission {
    &admitted_rule(programs, rule).admission
}

/// Lends the rule's coverage for the selected binding slice.
///
/// # Panics
///
/// Panics if `rule` has no coverage recorded for `slice`.
#[must_use = "Inspect the RuleCoverage to evaluate reachability and negative dependencies."]
pub fn coverage(programs: &Programs, rule: RuleOrdinal, slice: BindingSlice) -> &RuleCoverage {
    let state = programs.as_ref();
    let table = match slice {
        BindingSlice::Ordinary => &state.ordinary_coverage,
        BindingSlice::FileSlice => &state.slice_coverage,
    };
    let position = std::ops::Index::index(table, &rule);
    std::ops::Index::index(&state.coverages, usize::from(*position))
}

/// Lends the rule's emit descriptor from its lowered plan.
///
/// # Panics
///
/// Panics if `rule` has no written emit descriptor in `programs`.
#[must_use = "Inspect the PlanEmit descriptor to map findings."]
pub fn emit(programs: &Programs, rule: RuleOrdinal) -> &PlanEmit {
    let state = programs.as_ref();
    let position = std::ops::Index::index(&state.emit_index, &rule);
    std::ops::Index::index(&state.emits, usize::from(*position))
}

/// Lends the rule's original lowered cut.
///
/// # Panics
///
/// Panics if `rule` is not present in `programs`.
#[must_use = "Inspect the RuleCut to partition file and closed work."]
pub fn cut(programs: &Programs, rule: RuleOrdinal) -> &RuleCut {
    let state = programs.as_ref();
    if let Some(&position) = state.admitted_index.get(&rule)
        && let Some(remapped) = &std::ops::Index::index(&state.admitted, usize::from(position)).cut
    {
        return remapped;
    }
    let location = std::ops::Index::index(&state.plan_index, &rule);
    let catalog = std::ops::Index::index(&state.catalogs, usize::from(location.catalog));
    let planned = std::ops::Index::index(&catalog.rules, usize::from(location.planned));
    &planned.cut
}

/// Extract a plain-data [`crate::ProgramsSnapshot`] from a refusal-free [`Programs`].
///
/// # Errors
///
/// Returns [`crate::ProgramsSnapshotFault::HasRefusals`] when `programs` contains
/// refused or unplanned rules.
pub fn snapshot_programs(
    programs: &Programs,
) -> Result<
    crate::load::concepts::snapshot::types::ProgramsSnapshot,
    crate::load::concepts::snapshot::types::ProgramsSnapshotFault,
> {
    crate::load::concepts::snapshot::service::snapshot_programs(programs)
}

/// Restore a validated [`Programs`] from a [`crate::ProgramsSnapshot`].
///
/// # Errors
///
/// Returns [`crate::ProgramsRestoreFault`] if the dictionary, prepared program,
/// catalog steps, or index tables fail validation.
pub fn restore_programs(
    snapshot: crate::load::concepts::snapshot::types::ProgramsSnapshot,
) -> Result<Programs, crate::load::concepts::snapshot::types::ProgramsRestoreFault> {
    crate::load::concepts::snapshot::service::restore_programs(snapshot)
}
