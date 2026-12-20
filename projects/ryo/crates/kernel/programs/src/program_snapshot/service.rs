//! Plain-data snapshot and validated restore for [`Programs`].
use super::interface::ProgramSnapshotServicePort;
use super::types::{
    AdmittedRecordSnapshot, BindingNodesEntry, CompactCatalogSnapshot, CompactPlannedRuleSnapshot,
    LoadedRuleBindingSnapshot, OptionalRuleCut, OptionalSharedPlan, PlanLocationSnapshot,
    PlanPoolId, ProgramsRestoreFault, ProgramsSnapshot, ProgramsSnapshotFault, RuleIndexEntry,
    SharedLoadedPlanSnapshot, SnapshotStepIndex,
};
use crate::load::types::PlanOrigin;
use crate::load::types::RestoredPlanId;
use crate::load::types::RestoredPool;
use crate::load::types::{
    AdmittedRecord, CompactCatalog, CompactPlannedRule, LoadedRuleBinding, PlanLocation,
    PoolStepIndex, Programs, ProgramsState, SharedLoadedPlan, SharedPrograms,
};
use crate::selection::interface::SelectedServicePort;
use instrumentation::Instruments;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::snapshot::interface::SnapshotServicePort as PlanSnapshots;
use ryo_operators::snapshot::types::PreparedSnapshot;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::TextCount;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Snapshot all compacted catalogs from `state`.
fn snap_catalogs(catalogs: &[CompactCatalog]) -> Vec<CompactCatalogSnapshot> {
    catalogs
        .iter()
        .map(|catalog| CompactCatalogSnapshot {
            catalog_relations: catalog.relations.clone(),
            call_pool: catalog.step_pool.clone(),
            planned_rules: catalog
                .rules
                .iter()
                .map(|rule| CompactPlannedRuleSnapshot {
                    rule_ordinal: rule.rule,
                    pool_steps: rule
                        .step_indices
                        .iter()
                        .map(|idx| SnapshotStepIndex(idx.0))
                        .collect(),
                    rule_emit: rule.emit.clone(),
                    rule_cut: rule.cut.clone(),
                    rule_slice: rule.slice.clone(),
                    step_scopes: rule.scopes.clone(),
                })
                .collect(),
        })
        .collect()
}

/// Extracts program catalogs and their shared prepared plans for persistence.
#[derive(Debug, Clone)]
pub(super) struct ProgramSnapshotService<P, I, D> {
    /// Conversion for shared plans.
    plans: P,
    /// Serialize and validate frozen dictionary layers.
    dictionaries: D,
    /// Recorder selected by the root.
    instruments: I,
}
impl<P, I, D> SelectedServicePort for ProgramSnapshotService<P, I, D> {}
impl<P: PlanSnapshots, I: Instruments, D: InternServicePort> ProgramSnapshotService<P, I, D> {
    /// Install the plan format shared by both cache directions.
    #[must_use = "keep this service to transform program snapshots"]
    pub(super) const fn new(plans: P, dictionaries: D, instruments: I) -> Self {
        Self {
            plans,
            dictionaries,
            instruments,
        }
    }
    /// Snapshot an optional [`SharedLoadedPlan`], retaining its validated pool ID if restored.
    fn snap_shared_build(
        &self,
        shared_build: Option<&SharedLoadedPlan>,
        plans: &mut Vec<PreparedSnapshot>,
        restored_id: Option<PlanPoolId>,
    ) -> OptionalSharedPlan {
        let Some(shared) = shared_build else {
            return OptionalSharedPlan::Absent;
        };
        let shared_plan_id = restored_id.unwrap_or_else(|| {
            plans.push(self.plans.snapshot_prepared(&shared.plan));
            PlanPoolId(0)
        });
        let binding_nodes = shared
            .nodes
            .as_ref()
            .iter()
            .map(|(&binding, list)| BindingNodesEntry {
                binding,
                node_ids: list.clone(),
            })
            .collect();
        let mut loaded_bindings: Vec<LoadedRuleBindingSnapshot> = shared
            .rule_bindings
            .iter()
            .map(|(&rule_ordinal, entry)| LoadedRuleBindingSnapshot {
                rule_ordinal,
                binding_number: entry.binding,
                dense_ordinal: entry.dense,
            })
            .collect();
        loaded_bindings.sort_unstable_by_key(|entry| entry.rule_ordinal);
        OptionalSharedPlan::Shared(SharedLoadedPlanSnapshot {
            shared_plan_id,
            binding_nodes,
            loaded_bindings,
        })
    }
}
impl<P: PlanSnapshots, I: Instruments, D: InternServicePort> ProgramSnapshotServicePort
    for ProgramSnapshotService<P, I, D>
{
    type Instruments = I;
    /// Extract a plain-data [`ProgramsSnapshot`] from a refusal-free [`Programs`].
    ///
    /// # Errors
    ///
    /// Returns [`ProgramsSnapshotFault::HasRefusals`] when `programs` retains load refusals or
    /// unplanned catalog rules.
    fn snapshot_programs(
        &self,
        programs: &Programs,
    ) -> Result<ProgramsSnapshot, ProgramsSnapshotFault> {
        self.instruments
            .measure_result(super::constants::SNAPSHOT_PROGRAMS.into(), || {
                let state = programs.0.0.as_ref();
                if !state.refusals.is_empty()
                    || state.catalogs.iter().any(|cat| !cat.unplanned.is_empty())
                {
                    return Err(ProgramsSnapshotFault::HasRefusals);
                }

                let mut plans = state
                    .restored_pool
                    .plans
                    .iter()
                    .map(|plan| self.plans.snapshot_prepared(plan))
                    .collect();
                let shared_build = self.snap_shared_build(
                    state.shared_build.as_ref(),
                    &mut plans,
                    state.restored_pool.shared_id.map(|id| PlanPoolId(id.0)),
                );
                let admitted = state
                    .admitted
                    .iter()
                    .map(|record| {
                        let plan_id = match record.origin {
                            PlanOrigin::Restored(index) => PlanPoolId(index.0),
                            PlanOrigin::Shared if state.shared_build.is_some() => PlanPoolId(0),
                            PlanOrigin::Individual | PlanOrigin::Shared => {
                                let id = PlanPoolId(u32::try_from(plans.len()).map_err(
                                    |_overflow| ProgramsSnapshotFault::CapacityExceeded,
                                )?);
                                plans.push(self.plans.snapshot_prepared(&record.plan));
                                id
                            }
                        };
                        Ok(AdmittedRecordSnapshot {
                            plan_id,
                            rule_bases: record.bases.to_vec(),
                            rule_hosted: record.hosted.to_vec(),
                            rule_admission: record.admission,
                            remapped_cut: match &record.cut {
                                None => OptionalRuleCut::Absent,
                                Some(cut) => OptionalRuleCut::Cut(cut.clone()),
                            },
                        })
                    })
                    .collect::<Result<_, ProgramsSnapshotFault>>()?;

                let catalogs = snap_catalogs(&state.catalogs);

                let plan_index = state
                    .plan_index
                    .iter()
                    .map(|(&rule_ordinal, loc)| PlanLocationSnapshot {
                        rule_ordinal,
                        catalog_index: loc.catalog,
                        planned_index: loc.planned,
                    })
                    .collect();

                Ok(ProgramsSnapshot {
                    symbols: self
                        .dictionaries
                        .snapshot_frozen(&state.symbols)
                        .map_err(|_overflow| ProgramsSnapshotFault::CapacityExceeded)?,
                    absent: state.absent,
                    plans,
                    catalogs,
                    admitted_index: state
                        .admitted_index
                        .iter()
                        .map(|(&rule, &index)| RuleIndexEntry { rule, index })
                        .collect(),
                    admitted,
                    emit_index: state
                        .emit_index
                        .iter()
                        .map(|(&rule, &index)| RuleIndexEntry { rule, index })
                        .collect(),
                    emits: state.emits.clone(),
                    ordinary_coverage: state
                        .ordinary_coverage
                        .iter()
                        .map(|(&rule, &index)| RuleIndexEntry { rule, index })
                        .collect(),
                    slice_coverage: state
                        .slice_coverage
                        .iter()
                        .map(|(&rule, &index)| RuleIndexEntry { rule, index })
                        .collect(),
                    coverages: state.coverages.clone(),
                    plan_index,
                    shared_build,
                })
            })
    }
    /// Restore a validated [`Programs`] from a [`ProgramsSnapshot`], re-sharing each deduplicated
    /// `Arc<PreparedProgram>` across `shared_build` and every admitted rule.
    ///
    /// # Errors
    ///
    /// Returns [`ProgramsRestoreFault`] if dictionary restoration, prepared-program restoration, or
    /// any index table fails bounds or uniqueness validation.
    fn restore_programs(
        &self,
        snapshot: ProgramsSnapshot,
    ) -> Result<Programs, ProgramsRestoreFault> {
        self.instruments
            .measure_result(super::constants::RESTORE_PROGRAMS.into(), || {
                let symbols = self
                    .dictionaries
                    .restore_frozen(snapshot.symbols)
                    .map_err(ProgramsRestoreFault::InvalidSymbols)?;
                let sym_count = u64::from(TextCount::from(&symbols));
                let absent_raw = u64::from(u32::from(snapshot.absent));
                if (sym_count == 0_u64 && absent_raw != 0_u64)
                    || (sym_count > 0_u64 && absent_raw >= sym_count)
                {
                    return Err(ProgramsRestoreFault::InvalidAbsentWord);
                }

                let plans: Vec<Arc<PreparedProgram>> = snapshot
                    .plans
                    .into_iter()
                    .map(|plan_snap| {
                        self.plans
                            .restore_prepared(plan_snap)
                            .map(Arc::new)
                            .map_err(ProgramsRestoreFault::InvalidPrepared)
                    })
                    .collect::<Result<Vec<_>, _>>()?;

                let catalogs: Vec<CompactCatalog> = snapshot
                    .catalogs
                    .into_iter()
                    .map(restore_catalog)
                    .collect::<Result<Vec<_>, _>>()?;

                let admitted = restore_admitted_records(snapshot.admitted, &plans)?;

                let admitted_index =
                    restore_index_map(snapshot.admitted_index, Count::from(admitted.len()))?;
                let emit_index =
                    restore_index_map(snapshot.emit_index, Count::from(snapshot.emits.len()))?;
                for (rule, &emit_pos) in &emit_index {
                    if let Some(&adm_pos) = admitted_index.get(rule)
                        && let Some(record) = admitted.get(usize::from(adm_pos))
                        && let Some(emit) = snapshot.emits.get(usize::from(emit_pos))
                        && usize::from(emit.step)
                            >= usize::from(PreparedOverview::from(record.plan.as_ref()).node_count)
                    {
                        return Err(ProgramsRestoreFault::InvalidNodeIndex);
                    }
                }
                let coverage_len = Count::from(snapshot.coverages.len());
                let ordinary_coverage =
                    restore_index_map(snapshot.ordinary_coverage, coverage_len)?;
                let slice_coverage = restore_index_map(snapshot.slice_coverage, coverage_len)?;

                let mut plan_index = BTreeMap::new();
                for loc in snapshot.plan_index {
                    let catalog = catalogs
                        .get(usize::from(loc.catalog_index))
                        .ok_or(ProgramsRestoreFault::InvalidIndexTable)?;
                    if usize::from(loc.planned_index) >= catalog.rules.len() {
                        return Err(ProgramsRestoreFault::InvalidIndexTable);
                    }
                    if plan_index
                        .insert(
                            loc.rule_ordinal,
                            PlanLocation {
                                catalog: loc.catalog_index,
                                planned: loc.planned_index,
                            },
                        )
                        .is_some()
                    {
                        return Err(ProgramsRestoreFault::InvalidIndexTable);
                    }
                }

                let shared_id = match &snapshot.shared_build {
                    OptionalSharedPlan::Shared(build) => {
                        Some(RestoredPlanId(build.shared_plan_id.0))
                    }
                    OptionalSharedPlan::Absent => None,
                };
                let shared_build = restore_shared_build(snapshot.shared_build, &plans)?;

                Ok(Programs(SharedPrograms(Arc::new(ProgramsState {
                    symbols,
                    absent: snapshot.absent,
                    catalogs,
                    refusals: BTreeMap::new(),
                    admitted_index,
                    admitted,
                    emit_index,
                    emits: snapshot.emits,
                    ordinary_coverage,
                    slice_coverage,
                    coverages: snapshot.coverages,
                    plan_index,
                    shared_build,
                    restored_pool: RestoredPool { plans, shared_id },
                }))))
            })
    }
}

/// Validate that `id` is a valid node index inside `plan`.
fn check_plan_node(plan: &PreparedProgram, id: PlanNodeId) -> Result<(), ProgramsRestoreFault> {
    let idx =
        usize::try_from(u32::from(id)).map_err(|_err| ProgramsRestoreFault::InvalidNodeIndex)?;
    if idx >= usize::from(PreparedOverview::from(plan).node_count) {
        return Err(ProgramsRestoreFault::InvalidNodeIndex);
    }
    Ok(())
}

/// Rebuild a bounds-checked `BTreeMap<RuleOrdinal, Count>` targeting a slice of length `limit`.
fn restore_index_map(
    entries: Vec<RuleIndexEntry>,
    limit: Count,
) -> Result<BTreeMap<RuleOrdinal, Count>, ProgramsRestoreFault> {
    let max_len = usize::from(limit);
    let mut map = BTreeMap::new();
    for entry in entries {
        if usize::from(entry.index) >= max_len || map.insert(entry.rule, entry.index).is_some() {
            return Err(ProgramsRestoreFault::InvalidIndexTable);
        }
    }
    Ok(map)
}

/// Validate and rebuild one [`CompactCatalog`] from its snapshot.
fn restore_catalog(snap: CompactCatalogSnapshot) -> Result<CompactCatalog, ProgramsRestoreFault> {
    let pool_len = snap.call_pool.len();
    let mut rules = Vec::with_capacity(snap.planned_rules.len());
    let mut indices = HashMap::with_capacity(snap.planned_rules.len());

    for (rule_pos, rule_snap) in snap.planned_rules.into_iter().enumerate() {
        let step_len = rule_snap.pool_steps.len();
        if rule_snap.step_scopes.len() != step_len {
            return Err(ProgramsRestoreFault::InvalidCatalogStep);
        }
        if let RuleEmit::Written(emit_info) = &rule_snap.rule_emit
            && usize::from(emit_info.step) >= step_len
        {
            return Err(ProgramsRestoreFault::InvalidCatalogStep);
        }
        if let RuleCut::Split(cut) = &rule_snap.rule_cut
            && (cut.steps.len() != step_len
                || cut
                    .crossing
                    .iter()
                    .any(|cross| usize::from(cross.step) >= step_len))
        {
            return Err(ProgramsRestoreFault::InvalidCatalogStep);
        }
        if let RuleSlice::Sliced(slice) = &rule_snap.rule_slice
            && slice.steps.len() != step_len
        {
            return Err(ProgramsRestoreFault::InvalidCatalogStep);
        }
        let mut step_indices = Vec::with_capacity(step_len);
        for raw_idx in rule_snap.pool_steps {
            let idx = usize::try_from(raw_idx.0)
                .map_err(|_err| ProgramsRestoreFault::InvalidCatalogStep)?;
            if idx >= pool_len {
                return Err(ProgramsRestoreFault::InvalidCatalogStep);
            }
            step_indices.push(PoolStepIndex(raw_idx.0));
        }
        if indices
            .insert(rule_snap.rule_ordinal, Count::from(rule_pos))
            .is_some()
        {
            return Err(ProgramsRestoreFault::InvalidIndexTable);
        }
        rules.push(CompactPlannedRule {
            rule: rule_snap.rule_ordinal,
            step_indices: step_indices.into_boxed_slice(),
            emit: rule_snap.rule_emit,
            cut: rule_snap.rule_cut,
            slice: rule_snap.rule_slice,
            scopes: rule_snap.step_scopes,
        });
    }

    Ok(CompactCatalog {
        relations: snap.catalog_relations,
        step_pool: snap.call_pool,
        rules,
        unplanned: Vec::new(),
        indices,
    })
}

/// Restores an optional [`SharedLoadedPlan`] after validating all plan and node indices.
fn restore_shared_build(
    shared_snap: OptionalSharedPlan,
    plans: &[Arc<PreparedProgram>],
) -> Result<Option<SharedLoadedPlan>, ProgramsRestoreFault> {
    let OptionalSharedPlan::Shared(shared_snap) = shared_snap else {
        return Ok(None);
    };
    let plan_idx = usize::try_from(shared_snap.shared_plan_id.0)
        .map_err(|_err| ProgramsRestoreFault::InvalidPlanIndex)?;
    let plan = plans
        .get(plan_idx)
        .map(Arc::clone)
        .ok_or(ProgramsRestoreFault::InvalidPlanIndex)?;
    let mut bindings_map = BTreeMap::new();
    for entry in shared_snap.binding_nodes {
        for &node_id in &entry.node_ids {
            check_plan_node(&plan, node_id)?;
        }
        if bindings_map.insert(entry.binding, entry.node_ids).is_some() {
            return Err(ProgramsRestoreFault::InvalidIndexTable);
        }
    }
    let mut rule_bindings = HashMap::with_capacity(shared_snap.loaded_bindings.len());
    for entry in shared_snap.loaded_bindings {
        if !bindings_map.contains_key(&entry.binding_number) {
            return Err(ProgramsRestoreFault::InvalidIndexTable);
        }
        if rule_bindings
            .insert(
                entry.rule_ordinal,
                LoadedRuleBinding {
                    binding: entry.binding_number,
                    dense: entry.dense_ordinal,
                },
            )
            .is_some()
        {
            return Err(ProgramsRestoreFault::InvalidIndexTable);
        }
    }
    Ok(Some(SharedLoadedPlan {
        plan,
        nodes: StepNodes::from(bindings_map),
        rule_bindings,
    }))
}

/// Validate and rebuild every [`AdmittedRecord`] against `plans`.
fn restore_admitted_records(
    records: Vec<AdmittedRecordSnapshot>,
    plans: &[Arc<PreparedProgram>],
) -> Result<Vec<AdmittedRecord>, ProgramsRestoreFault> {
    let mut admitted = Vec::with_capacity(records.len());
    for record_snap in records {
        let plan_idx = usize::try_from(record_snap.plan_id.0)
            .map_err(|_err| ProgramsRestoreFault::InvalidPlanIndex)?;
        let plan = plans
            .get(plan_idx)
            .map(Arc::clone)
            .ok_or(ProgramsRestoreFault::InvalidPlanIndex)?;
        for base in &record_snap.rule_bases {
            check_plan_node(&plan, base.node)?;
        }
        let cut = match record_snap.remapped_cut {
            OptionalRuleCut::Absent => None,
            OptionalRuleCut::Cut(remapped) => {
                if let RuleCut::Split(split) = &remapped {
                    let plan_nodes = usize::from(PreparedOverview::from(plan.as_ref()).node_count);
                    if split
                        .crossing
                        .iter()
                        .any(|cross| usize::from(cross.step) >= plan_nodes)
                    {
                        return Err(ProgramsRestoreFault::InvalidNodeIndex);
                    }
                }
                Some(remapped)
            }
        };
        admitted.push(AdmittedRecord {
            origin: PlanOrigin::Restored(RestoredPlanId(record_snap.plan_id.0)),
            plan,
            bases: record_snap.rule_bases.into_boxed_slice(),
            hosted: record_snap.rule_hosted.into_boxed_slice(),
            admission: record_snap.rule_admission,
            cut,
        });
    }
    Ok(admitted)
}
