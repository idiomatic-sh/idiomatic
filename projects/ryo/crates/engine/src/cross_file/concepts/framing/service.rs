//! Work-group planning across requests, host/fact binding, inventory numbering, and per-entry
//! input framing for cross-file evaluation.
use super::interface::{
    BoundFactsServicePort, BoundHostsServicePort, FrameEntryServicePort, FramingServicePort,
};
use super::schema::{NumberedInventory, RulePlan};
use super::types::{
    BoundRequestFacts, CacheAdmission, FactBindInput, FileSource, FrameEntryInput, FramedEval,
    HostBindRequest, LoadIndex, RequestIndex, ShardHostKey, ShardProjectKey, ShardScratch,
    ShardTableCache, WorkEntry, WorkGroupKey, WorkPlan,
};
use crate::cross_file::concepts::joined::interface::JoinedServicePort;
use crate::cross_file::concepts::joined::interface::JoinedSessionServicePort as _;
use crate::cross_file::concepts::joined::types::{InventoryPresence, JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::last_reader::types::{ReaderItem, RepeatEligibility};
use crate::cross_file::concepts::population::types::ProjectPopulationSlot;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::repeats::types::{
    CarriedMemoTable, HostedMemoTable, ProjectMemoTable,
};
use crate::cross_file::constants::{MAX_SHARD_CACHED_CELLS, MAX_SHARD_CACHED_TABLES};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFilePoint, CrossFileRun, RequestFile};
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::concepts::file_relations::interface::HostFillServicePort as _;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::ScanBinding;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::{FilePath, SourcePath};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::{HostedNumber, InputNumber};
use ryo_operators::run::interface::RunServicePort;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Deref;

use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use ryo_operators::steps::types::{PlanNodeId, RelationInput};
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::{ProgramBasesView, ProgramCutView};
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::schema::FilesystemFile;
use ryo_relations::catalog::types::{NameRef, Relation, RelationLookup, RowScope};
use ryo_relations::cells::interface::RelationsItem as _;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

impl<S> ShardTableCache<S>
where
    S: Tables,
{
    /// Charges `cells` against the shard cache budget if it fits within [`MAX_SHARD_CACHED_CELLS`].
    fn try_reserve_cells(&mut self, cells: Count) -> CacheAdmission {
        let Some(next) = usize::from(self.cached_cells).checked_add(usize::from(cells)) else {
            return CacheAdmission::OverBudget;
        };
        if next > MAX_SHARD_CACHED_CELLS {
            return CacheAdmission::OverBudget;
        }
        self.cached_cells = Count::from(next);
        CacheAdmission::Admitted
    }
}

/// Pure data key identifying one load source within a call without pointer identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LoadSourceKey {
    /// Load ordinal declared on the canonical [`ScanBinding`].
    BindingLoad(Count),
    /// Fallback when a closed rule references an out-of-range binding index.
    Unbound(RequestIndex),
}

/// Absent file IDs and source descriptors extracted from accepted request files.
struct AcceptedFileSlices<'a> {
    /// Joined file IDs that are absent on disk.
    missing_ids: BTreeSet<FileId>,
    /// Joined file IDs mapped to resident bytes or deferred disk paths.
    file_sources: FxHashMap<FileId, FileSource<'a>>,
}

/// Filters out syntax-rejected request files when `skipped` is non-empty.
fn filter_skipped_files<'a>(
    files: &[RequestFile<'a>],
    skipped: &[FilePath],
) -> Vec<RequestFile<'a>> {
    files
        .iter()
        .filter(|&req_file| {
            skipped
                .binary_search_by(|skip| skip.as_ref().cmp(SourcePath::from(req_file).as_ref()))
                .is_err()
        })
        .cloned()
        .collect()
}

/// Extracts absent file IDs and source descriptors from accepted request files.
fn partition_accepted_files<'a>(
    accepted: &[RequestFile<'a>],
    admitted_files: &[FileId],
) -> AcceptedFileSlices<'a> {
    let mut missing_ids = BTreeSet::new();
    let mut file_sources: FxHashMap<FileId, FileSource<'a>> = FxHashMap::default();
    for (req_file, &joined_id) in accepted.iter().zip(admitted_files.iter()) {
        match req_file {
            RequestFile::Absent { .. } => {
                let _ins = missing_ids.insert(joined_id);
            }
            RequestFile::Read { bytes, .. } => {
                let _prev = file_sources.insert(joined_id, FileSource::Resident(*bytes));
            }
            RequestFile::OnDisk { path, .. } => {
                let _prev = file_sources.insert(joined_id, FileSource::OnDisk(*path));
            }
            RequestFile::Unread { .. } => {}
        }
    }
    AcceptedFileSlices {
        missing_ids,
        file_sources,
    }
}

/// Collects bound host tables in sorted `HostedNumber` order for repeat and node-reuse memos.
fn collect_hosted_for_memo<T: Clone>(
    binding: &ScanBinding,
    hosted: &FxHashMap<HostedNumber, T>,
) -> Vec<HostedMemoTable<T>> {
    let mut out: Vec<HostedMemoTable<T>> = Vec::with_capacity(hosted.len());
    for &source in &binding.hosted {
        if out.iter().any(|item| item.number == source.table) {
            continue;
        }
        if let Some(table) = hosted.get(&source.table) {
            out.push(HostedMemoTable {
                number: source.table,
                table: table.clone(),
            });
        }
    }
    out.sort_by_key(|item| item.number);
    out
}

/// Collects joined frontier tables in sorted `InputNumber` order for repeat memo comparison.
fn collect_carried_for_memo<T: Clone>(
    frontiers: &FxHashMap<InputNumber, T>,
) -> Vec<CarriedMemoTable<T>> {
    let mut out: Vec<CarriedMemoTable<T>> = frontiers
        .iter()
        .map(|(&input, table)| CarriedMemoTable {
            input,
            table: table.clone(),
        })
        .collect();
    out.sort_by_key(|item| item.input);
    out
}
impl<S> Default for ShardTableCache<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            host_tables: BTreeMap::new(),
            project_tables: BTreeMap::new(),
            inventory_numbers: FxHashMap::default(),
            cached_cells: Count::from(0_usize),
        }
    }
}
/// Framing policy or a single worker pass.
pub(super) struct FramingService<P, B> {
    /// Selected dependency set or the parent policy.
    policy: P,
    /// Active recorder or the bound worker.
    binding: B,
}
impl<P, B> From<(P, B)> for FramingService<P, B> {
    fn from((policy, binding): (P, B)) -> Self {
        Self { policy, binding }
    }
}
/// Collaborators selected for framing.
pub(super) struct FramingParts<C, J, V, R, D> {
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
}
impl<K, C, J, V, R, I, D> FramingService<FramingParts<C, J, V, R, D>, I>
where
    C: Deref<Target = K> + Send + Sync,
    K: Catalog,
    J: JoinedServicePort,
    V: ReadinessServicePort,
    R: LastReaderServicePort,
    I: Instruments + Clone,
    D: FileRelationsServicePort + Send + Sync,
{
    /// Constructs a framing service owning `catalog`, `operators`, and `instruments`.
    pub(super) fn new(
        catalog: C,
        joined: J,
        readiness: V,
        last_reader: R,
        hosts: D,
        instruments: I,
    ) -> Self {
        Self {
            policy: FramingParts {
                catalog,
                joined,
                hosts,
                readiness,
                last_reader,
            },
            binding: instruments,
        }
    }
}
impl<K, C, J, V, R, I, D> FramingServicePort<I> for FramingService<FramingParts<C, J, V, R, D>, I>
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
    type Hosts<'a, S, W, H>
        = FramingService<&'a Self, (&'a mut W, &'a HostBindRequest<'a, H>)>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a,
        H: HostTables + 'a;
    type Facts<'a, S, W>
        = FramingService<&'a Self, (&'a mut W, &'a mut ShardTableCache<S>)>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a;
    type Frame<'a, 'r, 'p, S, W, H, O, L>
        = FramingService<
        &'a Self,
        (
            &'a mut ShardScratch<'p, S, L, I, W>,
            &'a FrameEntryInput<'r, S, H, O>,
        ),
    >
    where
        Self: 'a,
        'r: 'a,
        'p: 'a,
        S: Tables + 'r,
        W: RunServicePort<S> + 'a,
        H: HostTables + 'r,
        O: 'r,
        L: 'a,
        I: 'a;

    fn project_relations_for_rule(&self, programs: &Programs, rule: RuleOrdinal) -> Vec<Relation> {
        let mut rels = Vec::new();
        let Ok(bases) = ProgramBasesView::from((programs, rule)).0 else {
            return rels;
        };
        for base in bases {
            if let RelationLookup::Found(rel) = self
                .policy
                .catalog
                .relation_named(NameRef::from(base.name.as_ref()))
                && self.policy.catalog.scope_of(rel) == RowScope::Project
                && !rels.contains(&rel)
            {
                rels.push(rel);
            }
        }
        rels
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
            request_paths.push(
                req.files
                    .iter()
                    .map(|req_file| FilePath::from(SourcePath::from(req_file).as_ref().to_owned()))
                    .collect(),
            );
            request_file_ids.push(req.files.iter().map(AsRef::as_ref).copied().collect());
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
                let reads_frontiers = matches!(
                    ProgramCutView::from((req.programs, closed_rule.rule)).0,
                    Ok(RuleCut::Split(_))
                );
                let pop_slot = if self
                    .project_relations_for_rule(req.programs, closed_rule.rule)
                    .is_empty()
                {
                    ProjectPopulationSlot::None
                } else {
                    request_pop_slots
                        .get(req_idx)
                        .cloned()
                        .unwrap_or(ProjectPopulationSlot::None)
                };
                raw_entries.push((
                    order,
                    req_idx,
                    load,
                    *closed_rule,
                    reads_frontiers,
                    pop_slot,
                ));
            }
        }

        let reader_items: Vec<ReaderItem<'_>> = raw_entries
            .iter()
            .filter_map(|&(_, req_idx, _, closed_rule, reads_frontiers, _)| {
                let req = run.requests.get(req_idx)?;
                let files = request_paths.get(req_idx).map_or(&[][..], Vec::as_slice);
                let frontier_files = if reads_frontiers {
                    request_file_ids.get(req_idx).map_or(&[][..], Vec::as_slice)
                } else {
                    &[]
                };
                Some(ReaderItem {
                    binding: closed_rule.binding,
                    request: req.request,
                    inventory: req.inputs.inventory,
                    files,
                    frontier_files,
                })
            })
            .collect();
        let tracker = self.policy.last_reader.count_readers(&reader_items, joined);

        let mut grouped_map: BTreeMap<WorkGroupKey, Vec<WorkEntry>> = BTreeMap::new();
        for (idx, (order, req_idx, load, closed_rule, _reads_frontiers, project_slot)) in
            raw_entries.into_iter().enumerate()
        {
            if let (Some(req), Some(&scope)) = (run.requests.get(req_idx), tracker.scopes.get(idx))
            {
                let key = WorkGroupKey {
                    load,
                    rule: closed_rule.rule,
                    binding: closed_rule.binding,
                };
                grouped_map.entry(key).or_default().push(WorkEntry {
                    order,
                    request_index: RequestIndex(req_idx),
                    request: req.request,
                    binding: closed_rule.binding,
                    rule: closed_rule.rule,
                    rows: closed_rule.rows,
                    scope,
                    repeat: RepeatEligibility::from((&tracker, scope)),
                    project_slot,
                });
            }
        }
        WorkPlan {
            tracker,
            groups: grouped_map.into_values().collect(),
        }
    }
}
impl<'a, C, J, V, R, I, D, W, H, S> BoundHostsServicePort<S>
    for FramingService<
        &'a FramingService<FramingParts<C, J, V, R, D>, I>,
        (&'a mut W, &'a HostBindRequest<'a, H>),
    >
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
    ) -> Result<FxHashMap<HostedNumber, S::Table>, FileRefusal> {
        let service = self.policy;
        let (buffers, req) = self.binding;
        let start = service
            .binding
            .enter(CrossFilePoint::EvaluateBindHosted.into());
        let mut bound = FxHashMap::default();
        for &source in &req.binding.hosted {
            if bound.contains_key(&source.table) {
                continue;
            }
            let cache_key = ShardHostKey {
                request_index: req.request_index,
                supplier: source.supplier,
                table: source.table,
            };
            if let Some(cached) = table_cache.host_tables.get(&cache_key) {
                let _prev = bound.insert(source.table, cached.clone());
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let Some(host) = req.hosted_suppliers.get(supplier_idx) else {
                service.binding.leave(start, &[]);
                return Err(FileRefusal::Operator(OperatorFault::MissingInput));
            };
            let Some(shape) = host.shapes().get(table_idx) else {
                service.binding.leave(start, &[]);
                return Err(FileRefusal::Operator(OperatorFault::MissingInput));
            };
            let prepared = buffers.writes().prepare(shape);
            let mut filler = buffers.writes().write_filled(&prepared);
            if let Err(err) = D::Host::from((&service.policy.hosts, &mut filler))
                .fill_host(host.columns(source.table), words)
            {
                service.binding.leave(start, &[]);
                return Err(err);
            }
            let validated = match FillWriterServicePort::filled(filler) {
                Ok(filled_table) => filled_table,
                Err(err) => {
                    service.binding.leave(start, &[]);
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
                    for (col_idx, col) in cols.iter().enumerate() {
                        let cn = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
                        let cursor = reader.column(cn);
                        let mut out_col = remapped_filler.take();
                        out_col.reserve(rc);
                        for row_idx in 0_usize..rc {
                            let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                            let cell = cursor.at(rn);
                            let mapped = if col.kind == CellKind::File {
                                let idx = usize::try_from(u64::from(cell)).unwrap_or(usize::MAX);
                                inv_numbers
                                    .get(idx)
                                    .map_or(cell, |&id| CellWord::from(u64::from(u32::from(id))))
                            } else {
                                cell
                            };
                            out_col.push(mapped);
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
                    service.binding.leave(start, &[]);
                    return Err(err);
                }
            };
            let table_cells = {
                let reader = buffers.as_ref().read(&table);
                Count::from(
                    usize::from(reader.rows())
                        .saturating_mul(usize::from(reader.width()).max(1_usize)),
                )
            };
            if table_cache.host_tables.len() < MAX_SHARD_CACHED_TABLES
                && table_cache.try_reserve_cells(table_cells) == CacheAdmission::Admitted
            {
                let _cached = table_cache.host_tables.insert(cache_key, table.clone());
            }
            let _prev = bound.insert(source.table, table);
        }
        service.binding.leave(start, &[]);
        Ok(bound)
    }
}
impl<'a, K, C, J, V, R, I, D, W, S> BoundFactsServicePort<S>
    for FramingService<
        &'a FramingService<FramingParts<C, J, V, R, D>, I>,
        (&'a mut W, &'a mut ShardTableCache<S>),
    >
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
    fn bind_request_facts(
        self,
        input: &FactBindInput<'_, S>,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
    ) -> Result<BoundRequestFacts<S::Table>, FileRefusal> {
        let service = self.policy;
        let (buffers, table_cache) = self.binding;
        let mut facts: FxHashMap<RelationInput, S::Table> = FxHashMap::default();
        let mut project_for_memo: Vec<ProjectMemoTable<S::Table>> = Vec::new();
        let fs_name: &str = service.policy.catalog.name(FilesystemFile::RELATION).into();
        for base in ProgramBasesView::from((input.programs, input.rule))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?
        {
            let rel_input = base.input;
            if facts.contains_key(&rel_input) {
                continue;
            }
            if base.name.as_ref() == fs_name {
                let inv_table =
                    J::Session::<'_, S, _>::from((&service.policy.joined, &mut *buffers, ()))
                        .build_inventory_table(
                            input.admitted_files,
                            input.missing_ids,
                            input.inventory_state,
                        )?;
                let _prev = facts.insert(rel_input, inv_table);
                continue;
            }
            if let RelationLookup::Found(rel) = service
                .policy
                .catalog
                .relation_named(NameRef::from(base.name.as_ref()))
                && service.policy.catalog.scope_of(rel) == RowScope::Project
                && let Some(pop) = input.population
                && let Some(packed) = pop.tables.get(&rel)
            {
                let cache_key = input
                    .population_slot
                    .map(|population_slot| ShardProjectKey {
                        population_slot,
                        relation: rel,
                    });
                let mat = if let Some(key) = cache_key
                    && let Some(cached) = table_cache.project_tables.get(&key)
                {
                    cached.clone()
                } else {
                    let built =
                        J::Session::<'_, S, _>::from((&service.policy.joined, &mut *buffers, ()))
                            .materialize_project_table(rel, pop, packed, shard_paths, words)?;
                    let packed = PackTablesServicePort::packed(buffers.as_ref(), packed);
                    let cells = Count::from(
                        usize::from(packed.rows())
                            .saturating_mul(usize::from(packed.width()).max(1_usize)),
                    );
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
impl<'a, 'r, 'p, K, C, J, V, R, I, D, W, H, O, L, S> FrameEntryServicePort<'r, S>
    for FramingService<
        &'a FramingService<FramingParts<C, J, V, R, D>, I>,
        (
            &'a mut ShardScratch<'p, S, L, I, W>,
            &'a FrameEntryInput<'r, S, H, O>,
        ),
    >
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
    I: 'a,
{
    fn frame_ready_entry(self) -> Result<FramedEval<'r, S>, FileRefusal> {
        let service = self.policy;
        let (scratch, input) = self.binding;
        let inventory = input.req.inputs.inventory;
        let inventory_scope = input.entry.scope.inventory;
        let num_start = service.binding.enter(CrossFilePoint::JoinedNumber.into());
        let inv_result: Result<Arc<[FileId]>, FileRefusal> =
            if let Some(cached) = scratch.table_cache.inventory_numbers.get(&inventory_scope) {
                Ok(Arc::clone(cached))
            } else {
                let computed = NumberedInventory::try_from((inventory, &mut scratch.paths))
                    .map(|numbered| Arc::<[FileId]>::from(numbered.0));
                if let Ok(numbers) = &computed
                    && scratch.table_cache.inventory_numbers.len() < MAX_SHARD_CACHED_TABLES
                {
                    let _prev = scratch
                        .table_cache
                        .inventory_numbers
                        .insert(inventory_scope, Arc::clone(numbers));
                }
                computed
            };
        let inv_count = inv_result.as_ref().map_or(0_usize, |slice| slice.len());
        service.binding.leave(
            num_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(inv_count).unwrap_or(u64::MAX)),
            }],
        );
        let inv_numbers = inv_result?;
        let filtered_accepted: Vec<RequestFile<'r>>;
        let accepted: &[RequestFile<'r>] = if input.skipped.is_empty() {
            input.req.files
        } else {
            filtered_accepted = filter_skipped_files(input.req.files, input.skipped);
            &filtered_accepted
        };
        let admitted_files = service.policy.readiness.resolve_admitted_paths(
            accepted,
            input.req.inputs.inventory,
            &inv_numbers,
        )?;
        let host_req = HostBindRequest {
            request_index: input.entry.request_index,
            binding: input.binding,
            hosted_suppliers: input.req.hosted,
            inv_numbers: &inv_numbers,
        };
        let hosted = FramingService::from((service, (&mut scratch.buffers, &host_req)))
            .bind_request_hosts_cached(&mut scratch.words, &mut scratch.table_cache)?;
        let frontiers = match input.cut {
            RuleCut::Split(split_cut) => {
                let file_ids: Vec<FileId> = accepted.iter().map(AsRef::as_ref).copied().collect();
                J::Session::<'_, S, _>::from((&service.policy.joined, &mut scratch.buffers, ()))
                    .build_joined_frontiers(
                        split_cut,
                        &file_ids,
                        input.entry.binding,
                        input.entry.request,
                        input.joined,
                    )?
            }
            RuleCut::FileLocal | RuleCut::ProjectOnly => FxHashMap::default(),
        };

        let setup_start = service.binding.enter(CrossFilePoint::EvaluateSetup.into());
        let RulePlan { plan, emit } = RulePlan::try_from((input.req.programs, input.entry.rule))?;
        let mut carried_nodes = FxHashSet::default();
        if let RuleCut::Split(split_cut) = input.cut {
            for (cross_idx, crossing) in split_cut.crossing.iter().enumerate() {
                let node =
                    PlanNodeId::from(u32::try_from(usize::from(crossing.step)).unwrap_or(u32::MAX));
                let _ins = carried_nodes.insert(node);
                if let Some(table) = frontiers.get(&InputNumber::from(cross_idx)) {
                    scratch.buffers.seed(node, table.clone());
                }
            }
        }
        let carried_vec: Vec<PlanNodeId> = carried_nodes.iter().copied().collect();
        scratch.buffers.protect(&carried_vec);

        service.policy.readiness.validate_closed_plan(
            plan,
            emit.node,
            &carried_nodes,
            input.incomplete,
        )?;

        let accepted_slices = partition_accepted_files(accepted, &admitted_files);
        let inventory_state = if input.req.inputs.inventory.is_empty() {
            InventoryPresence::Empty
        } else {
            InventoryPresence::NonEmpty
        };
        let population_slot = match input.entry.project_slot {
            ProjectPopulationSlot::Active(slot) => Some(slot),
            ProjectPopulationSlot::None | ProjectPopulationSlot::Refused(_) => None,
        };
        let fact_input = FactBindInput {
            programs: input.req.programs,
            rule: input.entry.rule,
            admitted_files: &admitted_files,
            missing_ids: &accepted_slices.missing_ids,
            inventory_state,
            population_slot,
            population: input.population,
        };
        let bound_facts =
            FramingService::from((service, (&mut scratch.buffers, &mut scratch.table_cache)))
                .bind_request_facts(&fact_input, &mut scratch.paths, &mut scratch.words)?;
        service.binding.leave(setup_start, &[]);

        let carried_for_memo = collect_carried_for_memo(&frontiers);
        let hosted_for_memo = collect_hosted_for_memo(input.binding, &hosted);

        Ok(FramedEval {
            plan,
            emit,
            carried_nodes,
            admitted_files,
            hosted,
            frontiers,
            facts: bound_facts.facts,
            project_for_memo: bound_facts.project_for_memo,
            carried_for_memo,
            hosted_for_memo,
            file_sources: accepted_slices.file_sources,
        })
    }
}

impl<S: Tables, L, I, W> Debug for ShardScratch<'_, S, L, I, W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ShardScratch))
            .field(stringify!(host_tables), &self.table_cache.host_tables.len())
            .finish_non_exhaustive()
    }
}
