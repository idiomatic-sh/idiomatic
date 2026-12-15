//! Rule-group loading service, `Programs` constructor, and read-only selectors.
use super::constants::{
    ACCEPTED_NAME, LOAD_ASSEMBLE_POINT_NAME, LOAD_LOWER_POINT_NAME, LOAD_PARSE_POINT_NAME,
    LOAD_POINT_NAME, REFUSED_NAME, ROWS_IN_NAME, ROWS_OUT_NAME,
};
use super::interface::LoadServicePort;
use super::types::{
    Admission, AdmittedRecord, CompactCatalog, CompactPlannedRule, LoadEntry, LoadRequest,
    LoadedRules, PlanLocation, PoolStepIndex, ProgramBase, Programs, ProgramsCount,
    ProgramsOutcome, ProgramsPoint, ProgramsState, RuleCoverage, RuleRefusal, SharedPrograms,
};
use crate::bind::constants::{BIND_POINT_NAME, BIND_RULE_POINT_NAME};
use crate::load::concepts::assembly::interface::AssemblyServicePort;
use crate::load::concepts::catalog_parse::interface::CatalogParseServicePort;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_operators::{HostedNumber, OperatorCall, PreparedProgram, RuleOrdinal};
use ryo_plan::lower::types::{BindingSlice, Plan, PlanEmit, PlannedRule, RuleEmit, WorkerRule};
use ryo_plan::partition::types::RuleCut;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap};
use std::ops::Index;
use std::sync::Arc;

/// Load compatible packs in a single parse and assembly session.
#[derive(Debug)]
pub(super) struct LoadService<P, A, I> {
    /// Parses each distinct catalog once.
    parse: P,
    /// Admits rules into the shared program.
    assembly: A,
    /// Measures the complete load.
    instruments: I,
}
impl<P: CatalogParseServicePort, A: AssemblyServicePort, I: Instruments> LoadService<P, A, I> {
    /// Bind the dependencies chosen at construction.
    pub(super) fn new(parse: P, assembly: A, instruments: I) -> Self {
        Self {
            parse,
            assembly,
            instruments,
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
            if let Some(call) = compact_step_call(catalog, pool_idx) {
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
/// Look up one pooled [`OperatorCall`] by its compact [`PoolStepIndex`].
pub(crate) fn compact_step_call(
    catalog: &CompactCatalog,
    pool_index: PoolStepIndex,
) -> Option<&OperatorCall> {
    let Ok(idx) = usize::try_from(pool_index.0) else {
        return None;
    };
    catalog.step_pool.get(idx)
}
impl ProgramsCount {
    /// Build `rows_in` and `rows_out` measurement counts.
    pub(crate) fn rows(input: Count, output: Count) -> [MeasurementCount; 2] {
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
}

impl From<ProgramsPoint> for PointName {
    fn from(point: ProgramsPoint) -> Self {
        match point {
            ProgramsPoint::Load => const { instrumentation::point_literal(LOAD_POINT_NAME) },
            ProgramsPoint::LoadParse => {
                const { instrumentation::point_literal(LOAD_PARSE_POINT_NAME) }
            }
            ProgramsPoint::LoadLower => {
                const { instrumentation::point_literal(LOAD_LOWER_POINT_NAME) }
            }
            ProgramsPoint::LoadAssemble => {
                const { instrumentation::point_literal(LOAD_ASSEMBLE_POINT_NAME) }
            }
            ProgramsPoint::Bind => const { instrumentation::point_literal(BIND_POINT_NAME) },
            ProgramsPoint::BindRule => {
                const { instrumentation::point_literal(BIND_RULE_POINT_NAME) }
            }
        }
    }
}

impl From<ProgramsCount> for CountName {
    fn from(count: ProgramsCount) -> Self {
        match count {
            ProgramsCount::RowsIn => const { instrumentation::count_literal(ROWS_IN_NAME) },
            ProgramsCount::RowsOut => const { instrumentation::count_literal(ROWS_OUT_NAME) },
        }
    }
}

impl From<ProgramsOutcome> for OutcomeName {
    fn from(outcome: ProgramsOutcome) -> Self {
        match outcome {
            ProgramsOutcome::Accepted => const { instrumentation::outcome_literal(ACCEPTED_NAME) },
            ProgramsOutcome::Refused => const { instrumentation::outcome_literal(REFUSED_NAME) },
        }
    }
}

impl<P: CatalogParseServicePort, A: AssemblyServicePort, I: Instruments> LoadServicePort
    for LoadService<P, A, I>
{
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let load_start = self.instruments.enter(ProgramsPoint::Load.into());
        let total_rules: usize = request.packs.iter().map(|pack| pack.rules.len()).sum();

        let parsed = self.parse.parse_packs(&request);
        let loaded = self.assembly.build(&request, parsed);
        let accepted_count = Count::from(loaded.programs.as_ref().admitted.len());
        self.instruments.leave(
            load_start,
            &ProgramsCount::rows(Count::from(total_rules), accepted_count),
        );
        loaded
    }
}

/// Owns the seed, its reserved absent word, lowered catalogs, and ordered rule outcomes.
#[must_use = "Keep the constructed Programs value to read prepared rules and pass it to Bind::bind."]
pub fn programs(
    symbols: FrozenDictionary,
    absent: TextId,
    catalogs: Vec<Plan>,
    rules: Vec<LoadEntry>,
) -> Programs {
    let catalogs: Vec<CompactCatalog> = catalogs.into_iter().map(CompactCatalog::from).collect();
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
    let position = Index::index(&state.admitted_index, &rule);
    Index::index(&state.admitted, usize::from(*position))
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
    let position = Index::index(table, &rule);
    Index::index(&state.coverages, usize::from(*position))
}

/// Lends the rule's emit descriptor from its lowered plan.
///
/// # Panics
///
/// Panics if `rule` has no written emit descriptor in `programs`.
#[must_use = "Inspect the PlanEmit descriptor to map findings."]
pub fn emit(programs: &Programs, rule: RuleOrdinal) -> &PlanEmit {
    let state = programs.as_ref();
    let position = Index::index(&state.emit_index, &rule);
    Index::index(&state.emits, usize::from(*position))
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
        && let Some(remapped) = &Index::index(&state.admitted, usize::from(position)).cut
    {
        return remapped;
    }
    let location = Index::index(&state.plan_index, &rule);
    let catalog = Index::index(&state.catalogs, usize::from(location.catalog));
    let planned = Index::index(&catalog.rules, usize::from(location.planned));
    &planned.cut
}

impl From<Plan> for CompactCatalog {
    /// Deduplicate all per-rule `OperatorCall` vectors in `plan` into a shared pool, freeing duplicate
    /// call storage while keeping lossless on-demand reconstruction for fallback `Bind::bind` calls.
    fn from(plan: Plan) -> Self {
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
        Self {
            relations: plan.relations,
            step_pool,
            rules: compact_rules,
            unplanned: plan.unplanned,
            indices: plan.indices,
        }
    }
}
