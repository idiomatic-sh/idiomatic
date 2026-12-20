//! Work-group planning across requests, host/fact binding, inventory numbering, and per-entry
//! input framing for cross-file evaluation.
use super::interface::{
    BoundFactsServicePort, BoundHostsServicePort, FrameEntryServicePort, FramingServicePort,
};
use super::schema::{InventoryNumbers, RenumberedHostCell, RulePlan};
use super::types::{
    BoundHostTables, BoundRequestFacts, CacheAdmission, CarriedInputNode, FactBindInput,
    FrameEntryInput, FramedEval, FramedParts, HostBindRequest, LoadIndex, LoadSourceKey,
    RawWorkEntry, RequestIndex, RuleRelations, ShardHostKey, ShardProjectKey, ShardScratch,
    ShardTableCache, SplitCarried, WorkPlan,
};
use crate::cross_file::concepts::joined::interface::{
    JoinedFrontiersServicePort as _, JoinedServicePort, JoinedSessionServicePort as _,
};
use crate::cross_file::concepts::joined::types::{JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::last_reader::interface::{
    HandoverRetentionServicePort, LastReaderServicePort,
};
use crate::cross_file::concepts::last_reader::types::{ReaderItem, RepeatEligibility};
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::repeats::types::ProjectMemoTable;
use crate::cross_file::{
    constants::MAX_SHARD_CACHED_TABLES,
    schema::CrossFileCount,
    types::{CrossFilePoint, CrossFileRun, ProjectPopulationSlot, RequestFile},
};
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::{
    concepts::file_relations::interface::{FileRelationsServicePort, HostFillServicePort as _},
    errors::{FileRefusal, ProjectRefusal},
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::{
    operator_catalog::errors::OperatorFault,
    prepare::types::{HostedNumber, RuleOrdinal},
    run::interface::RunServicePort,
    steps::types::{PlanNodeId, RelationInput},
    worker_write::interface::WorkerWriteServicePort as _,
};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::load::types::{
    ProgramAbsentWordView, ProgramBasesView, ProgramCutView, Programs,
};
use ryo_relations::{
    catalog::{
        interface::CatalogServicePort as Catalog,
        schema::FilesystemFile,
        types::{NameRef, RelationLookup, RowScope},
    },
    cells::{interface::RelationsItem as _, types::FileId},
};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    fill_writer::interface::FillWriterServicePort,
    pack_tables::interface::PackTablesServicePort,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, Count, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
    table_fill::interface::TableFillServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::Presence;
use std::ops::Deref;
use std::sync::Arc;

mod memo;

/// Framing collaborator bundle and instrumentation retained for the coordinator lifetime.
pub(super) struct FramingService<C, J, V, R, I, D> {
    /// Shared relation catalog metadata.
    catalog: C,
    /// Joined project table materialization sub-service.
    joined: J,
    /// Resolve host text in the evaluation dictionary.
    hosts: D,
    /// Readiness and closed-plan validation sub-service.
    readiness: V,
    /// Last-reader reference counting sub-service.
    last_reader: R,
    /// Active measurement observer for framing phases.
    instruments: I,
}

/// Host-table binding pass bound to one worker's run buffers and host request.
pub(super) struct BoundHostsWriter<'a, Owner, W, H> {
    /// Owning framing service.
    owner: &'a Owner,
    /// Worker execution buffers for table preparation and filling.
    buffers: &'a mut W,
    /// Host binding request for the current rule entry.
    req: &'a HostBindRequest<'a, H>,
}

/// Fact-table binding and cache release pass bound to one worker's buffers and shard cache.
pub(super) struct BoundFactsWriter<'a, Owner, W, S: Tables> {
    /// Owning framing service.
    owner: &'a Owner,
    /// Worker execution buffers for table preparation and lookup.
    buffers: &'a mut W,
    /// Shard-local table cache storing materialized host and project tables.
    table_cache: &'a mut ShardTableCache<S>,
}

/// Ready-entry framing pass binding shard scratch, entry input, and retention tracker.
pub(super) struct FrameEntryWriter<'a, 'r, 'p, Owner, S: Tables, W, H, O, L, I, HRet> {
    /// Owning framing service.
    owner: &'a Owner,
    /// Shard-local execution scratch and table cache.
    scratch: &'a mut ShardScratch<'p, S, L, I, W>,
    /// Framed entry request metadata and joined handovers.
    input: &'a FrameEntryInput<'r, S, H, O>,
    /// Last-reader handover retention tracker for building joined frontiers.
    retention: &'a HRet,
}

/// Step transition pairing an updated framing writer with its intermediate output.
struct FrameStep<Writer, Out> {
    /// Framing writer carried to the next step.
    next: Writer,
    /// Intermediate value produced by the step.
    value: Out,
}

impl<'a, Owner, W, H> BoundHostsWriter<'a, Owner, W, H> {
    /// Binds owning framing service, worker buffers, and host bind request.
    pub(super) const fn with(
        owner: &'a Owner,
        buffers: &'a mut W,
        req: &'a HostBindRequest<'a, H>,
    ) -> Self {
        Self {
            owner,
            buffers,
            req,
        }
    }
}

impl<'a, Owner, W, S: Tables> BoundFactsWriter<'a, Owner, W, S> {
    /// Binds owning framing service, worker buffers, and shard table cache.
    pub(super) const fn with(
        owner: &'a Owner,
        buffers: &'a mut W,
        table_cache: &'a mut ShardTableCache<S>,
    ) -> Self {
        Self {
            owner,
            buffers,
            table_cache,
        }
    }
}

impl<'a, 'r, 'p, Owner, S: Tables, W, H, O, L, I, HRet>
    FrameEntryWriter<'a, 'r, 'p, Owner, S, W, H, O, L, I, HRet>
{
    /// Binds owning framing service, shard scratch, entry input, and handover retention.
    pub(super) const fn with(
        owner: &'a Owner,
        scratch: &'a mut ShardScratch<'p, S, L, I, W>,
        input: &'a FrameEntryInput<'r, S, H, O>,
        retention: &'a HRet,
    ) -> Self {
        Self {
            owner,
            scratch,
            input,
            retention,
        }
    }
}

impl<'a, Owner, W, H> From<(&'a Owner, (&'a mut W, &'a HostBindRequest<'a, H>))>
    for BoundHostsWriter<'a, Owner, W, H>
{
    fn from((owner, (buffers, req)): (&'a Owner, (&'a mut W, &'a HostBindRequest<'a, H>))) -> Self {
        Self::with(owner, buffers, req)
    }
}

impl<'a, Owner, W, S: Tables> From<(&'a Owner, (&'a mut W, &'a mut ShardTableCache<S>))>
    for BoundFactsWriter<'a, Owner, W, S>
{
    fn from(
        (owner, (buffers, table_cache)): (&'a Owner, (&'a mut W, &'a mut ShardTableCache<S>)),
    ) -> Self {
        Self::with(owner, buffers, table_cache)
    }
}

impl<'a, 'r, 'p, Owner, S: Tables, W, H, O, L, I, HRet>
    From<(
        &'a Owner,
        (
            &'a mut ShardScratch<'p, S, L, I, W>,
            &'a FrameEntryInput<'r, S, H, O>,
            &'a HRet,
        ),
    )> for FrameEntryWriter<'a, 'r, 'p, Owner, S, W, H, O, L, I, HRet>
{
    fn from(
        (owner, (scratch, input, retention)): (
            &'a Owner,
            (
                &'a mut ShardScratch<'p, S, L, I, W>,
                &'a FrameEntryInput<'r, S, H, O>,
                &'a HRet,
            ),
        ),
    ) -> Self {
        Self::with(owner, scratch, input, retention)
    }
}

impl<C, J, V, R, I: Instruments, D> FramingService<C, J, V, R, I, D> {
    /// Number one inventory and report the resolved path count, including cache hits.
    fn number_inventory(
        &self,
        inventory: &[FilePath],
        paths: &mut ShardPaths<'_>,
        scope: Count,
        retained: &mut FxHashMap<Count, Arc<[FileId]>>,
    ) -> Result<InventoryNumbers, FileRefusal> {
        let num_start = self.instruments.enter(CrossFilePoint::JoinedNumber.into());
        let inv_result = InventoryNumbers::try_from((inventory, paths, scope, retained));
        let inv_count = inv_result
            .as_ref()
            .map_or(0_usize, |numbers| numbers.0.len());
        self.instruments.leave(
            num_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(inv_count).unwrap_or(u64::MAX)),
            }],
        );
        inv_result
    }
}

impl<K, C, J, V, R, I, D> FramingService<C, J, V, R, I, D>
where
    C: Deref<Target = K> + Send + Sync,
    K: Catalog,
    J: JoinedServicePort,
    V: ReadinessServicePort,
    R: LastReaderServicePort,
    I: Instruments + Clone,
    D: FileRelationsServicePort + Send + Sync,
{
    /// Constructs a framing service owning `catalog`, `joined`, `readiness`, `last_reader`, `hosts`, and `instruments`.
    pub(super) fn new(
        catalog: C,
        joined: J,
        readiness: V,
        last_reader: R,
        hosts: D,
        instruments: I,
    ) -> Self {
        Self {
            catalog,
            joined,
            hosts,
            readiness,
            last_reader,
            instruments,
        }
    }
}

impl<K, C, J, V, R, I, D> FramingServicePort<I> for FramingService<C, J, V, R, I, D>
where
    C: Deref<Target = K> + Send + Sync,
    K: Catalog,
    J: JoinedServicePort,
    V: ReadinessServicePort,
    R: LastReaderServicePort,
    I: Instruments + Clone,
    D: FileRelationsServicePort + Send + Sync,
{
    type Joined = J;
    fn joined(&self) -> &Self::Joined {
        &self.joined
    }
    type Hosts<'a, S, W, H>
        = BoundHostsWriter<'a, Self, W, H>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a,
        H: HostTables + 'a;
    type Facts<'a, S, W>
        = BoundFactsWriter<'a, Self, W, S>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a;
    type Frame<'a, 'r, 'p, S, W, H, O, L, HRet>
        = FrameEntryWriter<'a, 'r, 'p, Self, S, W, H, O, L, I, HRet>
    where
        Self: 'a,
        'r: 'a,
        'p: 'a,
        S: Tables + 'r,
        W: RunServicePort<S> + 'a,
        H: HostTables + 'r,
        O: 'r,
        L: 'a,
        HRet: HandoverRetentionServicePort<S> + 'a,
        I: 'a;

    fn project_relations_for_rule(&self, programs: &Programs, rule: RuleOrdinal) -> RuleRelations {
        let mut rels = Vec::new();
        let Ok(bases) = ProgramBasesView::from((programs, rule)).0 else {
            return RuleRelations(rels);
        };
        for base in bases {
            if let RelationLookup::Found(rel) = self
                .catalog
                .relation_named(NameRef::from(base.name.as_ref()))
                && self.catalog.scope_of(rel) == RowScope::Project
                && !rels.contains(&rel)
            {
                rels.push(rel);
            }
        }
        RuleRelations(rels)
    }

    fn plan_work_groups<S, H, O>(
        &self,
        run: &CrossFileRun<'_, H, O>,
        request_pop_slots: &[ProjectPopulationSlot],
        joined: &JoinedHandovers<S>,
    ) -> WorkPlan
    where
        S: Tables,
    {
        let mut raw_entries = Vec::new();
        let mut request_paths: Vec<Vec<FilePath>> = Vec::with_capacity(run.requests.len());
        let mut request_file_ids: Vec<Vec<FileId>> = Vec::with_capacity(run.requests.len());
        let mut load_indices: FxHashMap<LoadSourceKey, LoadIndex> = FxHashMap::default();
        let mut next_load = 0_usize;

        for (req_idx, req) in run.requests.iter().enumerate() {
            request_paths.push(memo::request_paths(req.files));
            request_file_ids.push(memo::request_file_ids(req.files));
            for closed_rule in req.rules {
                let load_key = run
                    .bindings
                    .get(usize::from(closed_rule.binding.0))
                    .map_or(LoadSourceKey::Unbound(RequestIndex(req_idx)), |binding| {
                        LoadSourceKey::BindingLoad(binding.load)
                    });
                let load = *load_indices.entry(load_key).or_insert_with(|| {
                    let assigned = LoadIndex(next_load);
                    next_load = next_load.saturating_add(1_usize);
                    assigned
                });
                let order = Count::from(raw_entries.len());
                let reads_frontiers = if matches!(
                    ProgramCutView::from((req.programs, closed_rule.rule)).0,
                    Ok(RuleCut::Split(_))
                ) {
                    Presence::Present
                } else {
                    Presence::Absent
                };
                let pop_slot = if self
                    .project_relations_for_rule(req.programs, closed_rule.rule)
                    .0
                    .is_empty()
                {
                    ProjectPopulationSlot::None
                } else {
                    request_pop_slots
                        .get(req_idx)
                        .cloned()
                        .unwrap_or(ProjectPopulationSlot::None)
                };
                raw_entries.push(RawWorkEntry {
                    order,
                    req_index: RequestIndex(req_idx),
                    load,
                    closed_rule: *closed_rule,
                    reads_frontiers,
                    pop_slot,
                });
            }
        }

        let reader_items: Vec<ReaderItem<'_>> = raw_entries
            .iter()
            .filter_map(|raw| {
                let req = run.requests.get(raw.req_index.0)?;
                let files = request_paths
                    .get(raw.req_index.0)
                    .map_or(&[][..], Vec::as_slice);
                let frontier_files = if raw.reads_frontiers == Presence::Present {
                    request_file_ids
                        .get(raw.req_index.0)
                        .map_or(&[][..], Vec::as_slice)
                } else {
                    &[]
                };
                Some(ReaderItem {
                    binding: raw.closed_rule.binding,
                    request: req.request,
                    inventory: req.inputs.inventory,
                    files,
                    frontier_files,
                })
            })
            .collect();
        let tracker = self.last_reader.count_readers(&reader_items, joined);
        let request_places: Vec<_> = run.requests.iter().map(|req| req.request).collect();
        let repeat_flags: Vec<_> = tracker
            .scopes
            .iter()
            .map(|&scope| RepeatEligibility::from((&tracker, scope)))
            .collect();
        let groups =
            memo::group_work_plan(&request_places, raw_entries, &tracker.scopes, &repeat_flags);
        WorkPlan { tracker, groups }
    }
}

impl<'a, C, J, V, R, I, D, W, H, S> BoundHostsServicePort<S>
    for BoundHostsWriter<'a, FramingService<C, J, V, R, I, D>, W, H>
where
    I: Instruments + Clone,
    D: FileRelationsServicePort + Send + Sync,
    S: Tables + 'a,
    W: RunServicePort<S> + 'a,
    H: HostTables + 'a,
{
    fn bind_request_hosts_cached(
        self,
        words: &mut Dictionary,
        table_cache: &mut ShardTableCache<S>,
    ) -> Result<BoundHostTables<S::Table>, FileRefusal> {
        let owner = self.owner;
        let buffers = self.buffers;
        let req = self.req;
        let start = owner
            .instruments
            .enter(CrossFilePoint::EvaluateBindHosted.into());
        let mut bound = BoundHostTables(FxHashMap::default());
        for &source in &req.binding.hosted {
            if bound.0.contains_key(&source.table) {
                continue;
            }
            let cache_key = ShardHostKey {
                request_index: req.request_index,
                supplier: source.supplier,
                table: source.table,
            };
            if let Some(cached) = table_cache.host_tables.get(&cache_key) {
                let _prev = bound.0.insert(source.table, cached.clone());
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let Some(host) = req.hosted_suppliers.get(supplier_idx) else {
                owner.instruments.leave(start, &[]);
                return Err(FileRefusal::Operator(OperatorFault::MissingInput));
            };
            let Some(shape) = host.shapes().get(table_idx) else {
                owner.instruments.leave(start, &[]);
                return Err(FileRefusal::Operator(OperatorFault::MissingInput));
            };
            let prepared = buffers.writes().prepare(shape);
            let mut filler = buffers.writes().write_filled(&prepared);
            if let Err(err) = D::Host::from((&owner.hosts, &mut filler))
                .fill_host(host.columns(source.table), words)
            {
                owner.instruments.leave(start, &[]);
                return Err(err);
            }
            let validated = match FillWriterServicePort::filled(filler) {
                Ok(filled_table) => filled_table,
                Err(err) => {
                    owner.instruments.leave(start, &[]);
                    return Err(FileRefusal::Table(err));
                }
            };
            let raw_table = buffers.as_ref().bound(&validated);
            let table = match (|| {
                let inv_numbers = req.inv_numbers;
                let prepared = &prepared;
                let cols = Shape::as_ref(shape);
                if inv_numbers.is_empty() || !cols.iter().any(|col| col.kind == CellKind::File) {
                    return Ok(raw_table);
                }
                let mut remapped_filler = buffers.writes().write_filled(prepared);
                {
                    let reader = buffers.as_ref().read(&raw_table);
                    let rc = usize::from(reader.rows());
                    let rows = u32::try_from(rc).map_err(|_overflow| FileRefusal::OverBudget)?;
                    let width =
                        u32::try_from(cols.len()).map_err(|_overflow| FileRefusal::OverBudget)?;
                    for (col_idx, col) in (0..width).zip(cols) {
                        let cn = ColumnNumber::from(col_idx);
                        let cursor = reader.column(cn);
                        let mut out_col = remapped_filler.take();
                        out_col.0.reserve(rc);
                        for row_idx in 0..rows {
                            let rn = RowNumber::from(row_idx);
                            let cell = cursor.at(rn);
                            out_col
                                .0
                                .push(RenumberedHostCell::from((col.kind, cell, inv_numbers)).0);
                        }
                        remapped_filler.column(out_col);
                    }
                }
                buffers.writes().release(raw_table);
                let remapped_validated =
                    FillWriterServicePort::filled(remapped_filler).map_err(FileRefusal::Table)?;
                Ok(buffers.as_ref().bound(&remapped_validated))
            })() {
                Ok(table) => table,
                Err(err) => {
                    owner.instruments.leave(start, &[]);
                    return Err(err);
                }
            };
            let table_cells = {
                let reader = buffers.as_ref().read(&table);
                memo::table_cell_count(reader.rows(), reader.width())
            };
            if table_cache.host_tables.len() < MAX_SHARD_CACHED_TABLES
                && table_cache.try_reserve_cells(table_cells) == CacheAdmission::Admitted
            {
                let _cached = table_cache.host_tables.insert(cache_key, table.clone());
            }
            let _prev = bound.0.insert(source.table, table);
        }
        owner.instruments.leave(start, &[]);
        Ok(bound)
    }
}

impl<'a, K, C, J, V, R, I, D, W, S> BoundFactsServicePort<S>
    for BoundFactsWriter<'a, FramingService<C, J, V, R, I, D>, W, S>
where
    C: Deref<Target = K> + Send + Sync,
    K: Catalog,
    J: JoinedServicePort,
    V: ReadinessServicePort,
    R: LastReaderServicePort,
    I: Instruments + Clone,
    D: FileRelationsServicePort + Send + Sync,
    S: Tables + 'a,
    W: RunServicePort<S> + 'a,
{
    fn release_cached_tables(self) {
        let retired = std::mem::take(self.table_cache);
        for table in retired
            .host_tables
            .into_values()
            .chain(retired.project_tables.into_values())
        {
            self.buffers.writes().release(table);
        }
    }

    fn bind_request_facts(
        self,
        input: &FactBindInput<'_, S>,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
    ) -> Result<BoundRequestFacts<S::Table>, FileRefusal> {
        let owner = self.owner;
        let buffers = self.buffers;
        let table_cache = self.table_cache;
        let mut facts: FxHashMap<RelationInput, S::Table> = FxHashMap::default();
        let mut project_for_memo: Vec<ProjectMemoTable<S::Table>> = Vec::new();
        let fs_name: &str = owner.catalog.name(FilesystemFile::RELATION).into();
        for base in ProgramBasesView::from((input.programs, input.rule))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?
        {
            let rel_input = base.input;
            if facts.contains_key(&rel_input) {
                continue;
            }
            if base.name.as_ref() == fs_name {
                let inv_table = J::Session::<'_, S, _>::from((&owner.joined, &mut *buffers))
                    .build_inventory_table(
                        input.admitted_files,
                        input.missing_ids,
                        input.inventory_state,
                    )?;
                let _prev = facts.insert(rel_input, inv_table);
                continue;
            }
            if let RelationLookup::Found(rel) = owner
                .catalog
                .relation_named(NameRef::from(base.name.as_ref()))
                && owner.catalog.scope_of(rel) == RowScope::Project
                && let Some(pop) = input.population
                && let Some(packed) = pop.tables.get(&rel)
            {
                let absent = ProgramAbsentWordView::from(input.programs).0;
                let cache_key = input
                    .population_slot
                    .map(|population_slot| ShardProjectKey {
                        population_slot,
                        relation: rel,
                        absent,
                    });
                let mat = if let Some(cached) =
                    cache_key.and_then(|key| table_cache.project_tables.get(&key))
                {
                    cached.clone()
                } else {
                    let built = J::Session::<'_, S, _>::from((&owner.joined, &mut *buffers))
                        .materialize_project_table(rel, pop, packed, shard_paths, words, absent)?;
                    let packed = PackTablesServicePort::packed(buffers.as_ref(), packed);
                    let cells = memo::table_cell_count(packed.rows(), packed.width());
                    if let Some(key) = cache_key
                        && table_cache.project_tables.len() < MAX_SHARD_CACHED_TABLES
                        && table_cache.try_reserve_cells(cells) == CacheAdmission::Admitted
                    {
                        let _cached = table_cache.project_tables.insert(key, built.clone());
                    }
                    built
                };
                project_for_memo.push(ProjectMemoTable {
                    input: rel_input,
                    table: mat.clone(),
                });
                let _prev = facts.insert(rel_input, mat);
            }
        }
        Ok(BoundRequestFacts {
            facts,
            project_for_memo,
        })
    }
}

impl<'a, 'r, 'p, Owner, S, W, H, O, L, I, HRet>
    FrameEntryWriter<'a, 'r, 'p, Owner, S, W, H, O, L, I, HRet>
where
    Owner: FramingServicePort<I>,
    'r: 'a,
    'p: 'a,
    S: Tables + 'r,
    W: RunServicePort<S> + 'a,
    H: HostTables + 'r,
    O: 'r,
    L: 'a,
    HRet: HandoverRetentionServicePort<S> + 'a,
    I: Instruments + 'a,
{
    /// Binds host tables for one request via [`FramingServicePort::Hosts`].
    fn bind_hosts_step(
        self,
        inv_numbers: &[FileId],
    ) -> Result<FrameStep<Self, FxHashMap<HostedNumber, S::Table>>, FileRefusal> {
        let host_req = memo::host_bind_request(self.input, inv_numbers);
        let hosted = Owner::Hosts::from((self.owner, (&mut self.scratch.buffers, &host_req)))
            .bind_request_hosts_cached(&mut self.scratch.words, &mut self.scratch.table_cache)?
            .0;
        Ok(FrameStep {
            next: self,
            value: hosted,
        })
    }

    /// Binds fact tables for one request via [`FramingServicePort::Facts`].
    fn bind_facts_step(
        self,
        fact_input: &FactBindInput<'_, S>,
    ) -> Result<BoundRequestFacts<S::Table>, FileRefusal> {
        Owner::Facts::from((
            self.owner,
            (&mut self.scratch.buffers, &mut self.scratch.table_cache),
        ))
        .bind_request_facts(fact_input, &mut self.scratch.paths, &mut self.scratch.words)
    }
}

impl<'a, 'r, 'p, K, C, J, V, R, I, D, W, H, O, L, S, HRet> FrameEntryServicePort<'r, S>
    for FrameEntryWriter<'a, 'r, 'p, FramingService<C, J, V, R, I, D>, S, W, H, O, L, I, HRet>
where
    C: Deref<Target = K> + Send + Sync,
    K: Catalog,
    J: JoinedServicePort,
    V: ReadinessServicePort,
    R: LastReaderServicePort,
    I: Instruments + Clone,
    D: FileRelationsServicePort + Send + Sync,
    'r: 'a,
    'p: 'a,
    S: Tables + 'r,
    W: RunServicePort<S> + 'a,
    H: HostTables + 'r,
    O: 'r,
    L: 'a,
    HRet: HandoverRetentionServicePort<S> + 'a,
    I: Instruments + 'a,
{
    fn frame_ready_entry(mut self) -> Result<FramedEval<'r, S>, FileRefusal> {
        let owner = self.owner;
        let InventoryNumbers(inv_numbers) = owner.number_inventory(
            self.input.req.inputs.inventory,
            &mut self.scratch.paths,
            self.input.entry.scope.inventory,
            &mut self.scratch.table_cache.inventory_numbers,
        )?;
        let filtered = memo::filter_skipped_opt(self.input.req.files, self.input.skipped);
        let accepted: &[RequestFile<'r>] = filtered.as_deref().unwrap_or(self.input.req.files);
        let admitted_files = owner
            .readiness
            .resolve_admitted_paths(accepted, self.input.req.inputs.inventory, &inv_numbers)?
            .0;
        let FrameStep {
            next,
            value: hosted,
        } = self.bind_hosts_step(&inv_numbers)?;
        self = next;
        let input = self.input;
        let frontiers = match input.cut {
            RuleCut::Split(split_cut) => {
                let file_ids: Vec<FileId> = accepted.iter().map(AsRef::as_ref).copied().collect();
                J::Frontiers::<'_, S, _, _>::from((
                    &owner.joined,
                    &mut self.scratch.buffers,
                    self.retention,
                ))
                .build_joined_frontiers(
                    split_cut,
                    &file_ids,
                    input.entry.binding,
                    input.entry.request,
                    input.joined,
                )?
                .0
            }
            RuleCut::FileLocal | RuleCut::ProjectOnly => FxHashMap::default(),
        };

        let setup_start = owner
            .instruments
            .enter(CrossFilePoint::EvaluateSetup.into());
        let outcome = (|| -> Result<FramedEval<'r, S>, FileRefusal> {
            let RulePlan { plan, emit } =
                RulePlan::try_from((input.req.programs, input.entry.rule))?;
            let SplitCarried {
                pairs: carried_pairs,
                nodes: carried_nodes,
            } = match input.cut {
                RuleCut::Split(split_cut) => memo::collect_split_carried(split_cut),
                RuleCut::FileLocal | RuleCut::ProjectOnly => SplitCarried::default(),
            };
            for CarriedInputNode {
                input: input_num,
                node,
            } in carried_pairs
            {
                if let Some(table) = frontiers.get(&input_num) {
                    self.scratch.buffers.seed(node, table.clone());
                }
            }
            let carried_vec: Vec<PlanNodeId> = carried_nodes.0.iter().copied().collect();
            self.scratch.buffers.protect(&carried_vec);
            owner.readiness.validate_closed_plan(
                plan,
                emit.node,
                &carried_nodes,
                input.incomplete,
            )?;
            let accepted_slices = memo::partition_accepted_files(accepted, &admitted_files);
            let fact_input =
                memo::build_fact_bind_input(input, &admitted_files, &accepted_slices.missing_ids);
            let bound_facts = self.bind_facts_step(&fact_input)?;
            Ok(memo::build_framed_eval(
                FramedParts {
                    plan,
                    emit,
                    carried_nodes,
                    admitted_files,
                    hosted,
                    frontiers,
                    bound_facts,
                    file_sources: accepted_slices.file_sources,
                },
                input.binding,
            ))
        })();
        owner.instruments.leave(setup_start, &[]);
        outcome
    }
}
