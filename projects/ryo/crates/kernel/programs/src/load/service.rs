//! Rule-group loading service, `Programs` constructor, and read-only selectors.
use super::constants::{
    ACCEPTED_NAME, LOAD_ASSEMBLE_POINT_NAME, LOAD_LOWER_POINT_NAME, LOAD_PARSE_POINT_NAME,
    LOAD_POINT_NAME, REFUSED_NAME, ROWS_IN_NAME, ROWS_OUT_NAME,
};
use super::interface::LoadServicePort;
use super::types::PlanLookup;
use super::types::ProgramAbsentWordView;
use super::types::ProgramAdmissionView;
use super::types::ProgramBasesView;
use super::types::ProgramCoverageView;
use super::types::ProgramCutView;
use super::types::ProgramEmitView;
use super::types::ProgramHostedView;
use super::types::ProgramParts;
use super::types::ProgramPlanView;
use super::types::ProgramSymbolsView;
use super::types::{
    AdmittedRecord, CompactCatalog, CompactPlannedRule, LoadRequest, LoadedRules, PlanLocation,
    PoolStepIndex, Programs, ProgramsCount, ProgramsOutcome, ProgramsPoint, ProgramsState,
    SharedPrograms,
};
use super::types::{PlannedEntry, RowCounts, WorkerPlan};
use crate::bind::constants::{BIND_POINT_NAME, BIND_RULE_POINT_NAME};
use crate::load::concepts::assembly::interface::AssemblyServicePort;
use crate::load::concepts::catalog_parse::interface::CatalogParseServicePort;
use crate::load::errors::RuleRefusal;
use crate::load::types::PlanOrigin;
use crate::load::types::RestoredPool;
use crate::selection::interface::SelectedServicePort;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::WorkerRule;
use ryo_table::table::types::Count;
use ryo_table::table::types::TableOrdinal;
use std::collections::{BTreeMap, HashMap};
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
impl<P, A, I> SelectedServicePort for LoadService<P, A, I> {}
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
/// Reconstruct a temporary [`Plan`] containing only the rules referenced by `workers` so fallback
/// `Lower::logical` calls run without keeping all rule steps expanded in memory.
impl From<(&CompactCatalog, &[WorkerRule])> for WorkerPlan {
    fn from((catalog, workers): (&CompactCatalog, &[WorkerRule])) -> Self {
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
                if let Some(call) = catalog.step_pool.get(usize::from(pool_idx)) {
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
        Self(Plan {
            relations: catalog.relations.clone(),
            rules,
            unplanned: catalog.unplanned.clone(),
            indices,
        })
    }
}
/// Use a non-addressable index if this target cannot hold the pool offset.
impl From<PoolStepIndex> for usize {
    fn from(index: PoolStepIndex) -> Self {
        Self::try_from(index.0).unwrap_or(Self::MAX)
    }
}
impl From<(Count, Count)> for RowCounts {
    fn from((input, output): (Count, Count)) -> Self {
        Self([
            MeasurementCount {
                name: ProgramsCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(usize::from(input)).unwrap_or(u64::MAX)),
            },
            MeasurementCount {
                name: ProgramsCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(usize::from(output)).unwrap_or(u64::MAX)),
            },
        ])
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
        let accepted_count = Count::from(loaded.programs.0.0.admitted.len());
        self.instruments.leave(
            load_start,
            &RowCounts::from((Count::from(total_rules), accepted_count)).0,
        );
        loaded
    }
}

impl From<ProgramParts> for Programs {
    fn from(
        ProgramParts {
            symbols,
            absent,
            catalogs,
            rules,
        }: ProgramParts,
    ) -> Self {
        let catalogs: Vec<CompactCatalog> =
            catalogs.into_iter().map(CompactCatalog::from).collect();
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
                        origin: PlanOrigin::Individual,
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

        Programs(SharedPrograms(Arc::new(ProgramsState {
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
            restored_pool: RestoredPool::default(),
            shared_build: None,
        })))
    }
}

/// Use the retained refusal whenever the caller asks about a failed rule.
fn missing_record(programs: &Programs, rule: RuleOrdinal) -> &RuleRefusal {
    programs
        .0
        .0
        .refusals
        .get(&rule)
        .unwrap_or(&RuleRefusal::MissingRecord)
}

/// Borrow an admitted rule, retaining the reason a request was refused.
fn admitted_rule(programs: &Programs, rule: RuleOrdinal) -> Result<&AdmittedRecord, &RuleRefusal> {
    let state = programs.0.0.as_ref();
    state
        .admitted_index
        .get(&rule)
        .and_then(|position| state.admitted.get(usize::from(*position)))
        .ok_or_else(|| missing_record(programs, rule))
}

impl From<Plan> for CompactCatalog {
    /// Deduplicate all per-rule `OperatorCall` vectors in `plan` into a shared pool, freeing duplicate
    /// call storage while keeping lossless on-demand reconstruction for fallback `Bind::bind` calls.
    fn from(plan: Plan) -> Self {
        let mut step_pool: Vec<OperatorCall> = Vec::new();
        let mut pool_index: HashMap<OperatorCall, PoolStepIndex> = HashMap::new();
        let mut compact_rules = Vec::with_capacity(plan.rules.len());
        for planned in plan.rules {
            // Preserve first-seen order while reusing the rule's owned call storage.
            let mut unique = planned.steps;
            let mut indices = Vec::with_capacity(unique.len());
            unique.retain(|call| {
                if let Some(&existing) = pool_index.get(call) {
                    indices.push(existing);
                    return false;
                }
                let next = PoolStepIndex(TableOrdinal::from_index(pool_index.len()).0);
                let _prev = pool_index.insert(call.clone(), next);
                indices.push(next);
                true
            });
            if step_pool.is_empty() {
                step_pool = unique;
            } else {
                step_pool.append(&mut unique);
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

impl<'a> From<&'a Programs> for ProgramSymbolsView<'a> {
    fn from(programs: &'a Programs) -> Self {
        Self(&programs.0.0.symbols)
    }
}
impl<'a> From<&'a Programs> for ProgramAbsentWordView {
    fn from(programs: &'a Programs) -> Self {
        Self(programs.0.0.absent)
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal)> for ProgramPlanView<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        Self(admitted_rule(programs, rule).map(|record| record.plan.as_ref()))
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal)> for ProgramBasesView<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        Self(admitted_rule(programs, rule).map(|record| record.bases.as_ref()))
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal)> for ProgramHostedView<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        Self(admitted_rule(programs, rule).map(|record| record.hosted.as_ref()))
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal)> for ProgramAdmissionView<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        Self(admitted_rule(programs, rule).map(|record| &record.admission))
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal, BindingSlice)> for ProgramCoverageView<'a> {
    fn from((programs, rule, slice): (&'a Programs, RuleOrdinal, BindingSlice)) -> Self {
        let state = programs.0.0.as_ref();
        let table = match slice {
            BindingSlice::Ordinary => &state.ordinary_coverage,
            BindingSlice::FileSlice => &state.slice_coverage,
        };
        Self(
            table
                .get(&rule)
                .and_then(|position| state.coverages.get(usize::from(*position)))
                .ok_or_else(|| missing_record(programs, rule)),
        )
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal)> for ProgramEmitView<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        let state = programs.0.0.as_ref();
        Self(
            state
                .emit_index
                .get(&rule)
                .and_then(|position| state.emits.get(usize::from(*position)))
                .ok_or_else(|| missing_record(programs, rule)),
        )
    }
}
impl<'a> From<(&'a Programs, RuleOrdinal)> for ProgramCutView<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        if let Ok(record) = admitted_rule(programs, rule)
            && let Some(cut) = &record.cut
        {
            return Self(Ok(cut));
        }
        Self(
            PlanLookup::from((programs, rule))
                .0
                .map(|entry| &entry.rule.cut)
                .ok_or_else(|| missing_record(programs, rule)),
        )
    }
}

impl<'a> From<(&'a Programs, RuleOrdinal)> for PlanLookup<'a> {
    fn from((programs, rule): (&'a Programs, RuleOrdinal)) -> Self {
        let state = programs.0.0.as_ref();
        Self(state.plan_index.get(&rule).and_then(|location| {
            let plan = state.catalogs.get(usize::from(location.catalog))?;
            let planned = plan.rules.get(usize::from(location.planned))?;
            Some(PlannedEntry {
                plan,
                rule: planned,
            })
        }))
    }
}
