//! Word-translation caching, column extent checks, engine relation
//! filling, host table loading, and named relation reads.
use super::types::ExtentBounds;
use super::types::FileDictionaryPoint;
use super::types::{
    CatalogFillMeta, CatalogSnapshot, EngineFillPartial, EngineFillRequest, EngineFillResult,
    EngineRelationKind, FillWordState, GroupTableCopy, NamedEntry, NamedReadBuffers,
    NamedReadContext, NamedReadResult, PackedHostTable, WordTranslationCache,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::concepts::catalog_snapshot::types::CapturedShape;
use crate::scan::constants::{
    SOFT_CAP_BASE_WORD_CACHE, SOFT_CAP_OWN_WORD_CACHE, WRONG_NAMED_TABLE_COUNT,
};
use crate::scan::errors::ProviderFault;
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::FileBytes;
use ryo_relations::catalog::types::NameRef;
use ryo_table::table::types::TableOrdinal;

use crate::scan::types::PartialRead;
use crate::scan::types::{ExecutablePermission, FileRead, HostSource, InputReadFailure};
use instrumentation::Instruments;
use instrumentation::PointName;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_tree::tree_read::types::Presence;

use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::worker_write::types::WordBindingSlot;

use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, PackedColumn, ReservedWords, RowCount, RowNumber,
    ShapeColumn, WordMap,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

#[cfg(test)]
use super::interface::JobHostServicePort;
use super::interface::{
    FileRelationsServicePort, GroupCopyServicePort, HostFillServicePort, NamedReadServicePort,
    RelationWriteServicePort, SharedHostServicePort,
};
#[cfg(test)]
use super::types::JobHostTableMap;
use super::types::SharedHostTableMap;
use std::collections::BTreeMap;
mod translation;
mod validation;
impl<T> Default for NamedReadResult<T> {
    fn default() -> Self {
        Self {
            tables: Vec::new(),
            errors: Vec::new(),
            partials: Vec::new(),
        }
    }
}

/// File translations and the source of engine-generated relations.
#[derive(Clone, Debug)]
pub(super) struct FileRelationsService<D, Tab, I> {
    /// Interning policy for the receiving dictionary.
    dictionaries: D,
    /// Cell and schema operations for the receiving store.
    table: Tab,
    /// Recorder for this worker and its borrowed operations.
    instruments: I,
}
impl<D, Tab, I: Instruments> FileRelationsService<D, Tab, I> {
    /// Keep the selected collaborators for this worker’s lifetime.
    pub(super) fn new(dictionaries: D, table: Tab, instruments: I) -> Self {
        Self {
            dictionaries,
            table,
            instruments,
        }
    }
}
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments> FileRelationsServicePort
    for FileRelationsService<D, Tab, I>
{
    fn count_lines(&self, bytes: FileBytes<'_>) -> Count {
        validation::count_lines(bytes)
    }
    fn check_column_extent(
        &self,
        kind: CellKind,
        name: NameRef<'_>,
        cells: impl Iterator<Item = CellWord>,
        bounds: ExtentBounds,
    ) -> Result<(), ProviderFault> {
        match validation::check_column_extent(kind, name, cells, bounds) {
            Some(fault) => Err(fault),
            None => Ok(()),
        }
    }
    type Dictionaries = D;
    fn dictionaries(&self) -> &D {
        &self.dictionaries
    }
    fn clear_file(&self, cache: &mut WordTranslationCache) {
        cache.own_words.clear();
        if cache.own_words.capacity() > SOFT_CAP_OWN_WORD_CACHE {
            cache.own_words.shrink_to(SOFT_CAP_OWN_WORD_CACHE);
        }
    }

    fn clear_all(&self, cache: &mut WordTranslationCache) {
        cache.base_snapshot = None;
        cache.base_words.clear();
        if cache.base_words.capacity() > SOFT_CAP_BASE_WORD_CACHE {
            cache.base_words.shrink_to(SOFT_CAP_BASE_WORD_CACHE);
        }
        self.clear_file(cache);
    }
    fn named_shape(&self, schema: &FileRelation) -> Shape {
        let columns = schema
            .columns
            .iter()
            .map(|col| ShapeColumn {
                name: ColumnName::from(<&str>::from(col.name).to_owned()),
                kind: col.kind,
            })
            .collect::<Vec<_>>();
        Shape::from(columns)
    }

    fn snapshot(
        &self,
        cache: &mut WordTranslationCache,
        file_dict: &Dictionary,
        run_dict: &mut Dictionary,
        reserved: &ReservedWords,
    ) -> WordMap {
        self.instruments
            .measure(FileDictionaryPoint::Snapshot.into(), || {
                self.build_map(cache, file_dict, run_dict, reserved)
            })
    }
    type Host<'a, T>
        = HostWriter<'a, Self, T>
    where
        Self: 'a,
        T: TableFillServicePort + 'a;
    type Shared<'a, S, H>
        = SharedHostWriter<'a, Self, S, H>
    where
        Self: 'a,
        S: Tables + 'a,
        H: HostTablesServicePort + 'a;
    #[cfg(test)]
    type Job<'a, W, H>
        = JobHostWriter<'a, Self, W, H>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        H: HostTablesServicePort + 'a;
    type Copy<'a, W, S>
        = GroupCopyWriter<'a, Self, W, S>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a,
        S: Tables + 'a;
    type Write<'a, W>
        = RelationWriter<'a, Self, W>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;
    type Named<'a, W, F>
        = NamedRelationWriter<'a, Self, W, F>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'a;
}
/// Intern one host table into its selected column sink.
pub(super) struct HostWriter<'a, P, T> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Destination that receives this host’s columns.
    fill: &'a mut T,
}
impl<'a, P, T> HostWriter<'a, P, T> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, fill: &'a mut T) -> Self {
        Self { policy, fill }
    }
}
impl<'a, P, T> From<(&'a P, &'a mut T)> for HostWriter<'a, P, T> {
    fn from((policy, fill): (&'a P, &'a mut T)) -> Self {
        Self::with(policy, fill)
    }
}
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments, T: TableFillServicePort>
    HostFillServicePort for HostWriter<'_, FileRelationsService<D, Tab, I>, T>
{
    fn fill_host<'a>(
        &mut self,
        columns: Result<
            impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'a>>>,
            FileRefusal,
        >,
        words: &mut Dictionary,
    ) -> Result<(), FileRefusal> {
        for column in columns? {
            let mut cells = self.fill.take();
            cells.0.clear();
            cells
                .0
                .extend(column.map(|value| self.policy.translate_host(value, words)));
            self.fill.column(cells);
        }
        Ok(())
    }
}
/// Prepare packed tables for all workers.
pub(super) struct SharedHostWriter<'a, P, S, H> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Store selected by the bound worker.
    store: &'a mut S,
    /// Suppliers in request ordinal order.
    suppliers: &'a [H],
}
impl<'a, P, S, H> SharedHostWriter<'a, P, S, H> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, store: &'a mut S, suppliers: &'a [H]) -> Self {
        Self {
            policy,
            store,
            suppliers,
        }
    }
}
impl<'a, P, S, H> From<(&'a P, &'a mut S, &'a [H])> for SharedHostWriter<'a, P, S, H> {
    fn from((policy, store, suppliers): (&'a P, &'a mut S, &'a [H])) -> Self {
        Self::with(policy, store, suppliers)
    }
}
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    S: Tables,
    H: HostTablesServicePort,
> SharedHostServicePort<S> for SharedHostWriter<'_, FileRelationsService<D, Tab, I>, S, H>
{
    fn fill_shared_host_tables(
        &mut self,
        referenced: &[HostSource],
        words: &mut Dictionary,
    ) -> SharedHostTableMap<S::Packed> {
        let store = &mut *self.store;
        let mut results = SharedHostTableMap(BTreeMap::new());
        for &source in referenced {
            if results.0.contains_key(&source) {
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let result = match self.suppliers.get(supplier_idx) {
                Some(host) => match host.shapes().get(table_idx) {
                    Some(shape) => {
                        let prepared = store.prepare(shape);
                        let mut filler = store.write_filled(&prepared);
                        let result = host.columns(source.table).map(|columns| {
                            for column in columns {
                                let mut cells = filler.take();
                                cells.0.clear();
                                cells.0.extend(
                                    column.map(|value| self.policy.translate_host(value, words)),
                                );
                                filler.column(cells);
                            }
                        });
                        match result {
                            Ok(()) => match FillWriterServicePort::filled(filler) {
                                Ok(validated) => {
                                    let table = store.bound(&validated);
                                    let width = Shape::as_ref(shape).len();
                                    let mut cols = Vec::with_capacity(width);
                                    cols.resize_with(width, || PackedColumn::Original);
                                    let packed = store
                                        .pack(&table, CellWord::from(0_u64), cols)
                                        .map_err(FileRefusal::Table);
                                    store.release(table);
                                    packed.map(|block| PackedHostTable {
                                        shape: shape.clone(),
                                        packed: block,
                                    })
                                }
                                Err(table_err) => Err(FileRefusal::Table(table_err)),
                            },
                            Err(refusal) => Err(refusal),
                        }
                    }
                    None => Err(FileRefusal::Operator(OperatorFault::MissingInput)),
                },
                None => Err(FileRefusal::Operator(OperatorFault::MissingInput)),
            };
            let _old = results.0.insert(source, result);
        }
        results
    }
}
#[cfg(test)]
/// Prepare unshared tables for a single job.
pub(super) struct JobHostWriter<'a, P, W, H> {
    policy: &'a P,
    buffers: &'a mut W,
    suppliers: &'a [H],
}
#[cfg(test)]
impl<'a, P, W, H> JobHostWriter<'a, P, W, H> {
    pub(super) fn with(policy: &'a P, buffers: &'a mut W, suppliers: &'a [H]) -> Self {
        Self {
            policy,
            buffers,
            suppliers,
        }
    }
}
#[cfg(test)]
impl<'a, P, W, H> From<(&'a P, &'a mut W, &'a [H])> for JobHostWriter<'a, P, W, H> {
    fn from((policy, buffers, suppliers): (&'a P, &'a mut W, &'a [H])) -> Self {
        Self::with(policy, buffers, suppliers)
    }
}
#[cfg(test)]
impl<
    P: FileRelationsServicePort,
    W: WorkerWriteServicePort<Store = S>,
    H: HostTablesServicePort,
    S: Tables,
> JobHostServicePort<S> for JobHostWriter<'_, P, W, H>
{
    fn fill_job_host_tables(
        &mut self,
        referenced: &[HostSource],
        words: &mut Dictionary,
    ) -> JobHostTableMap<S::Table> {
        let buffers = &mut *self.buffers;
        let mut results = JobHostTableMap(BTreeMap::new());
        for &source in referenced {
            if results.0.contains_key(&source) {
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let result = match self.suppliers.get(supplier_idx) {
                Some(host) => match host.shapes().get(table_idx) {
                    Some(shape) => {
                        let prepared = buffers.prepare(shape);
                        let mut filler = buffers.write_filled(&prepared);
                        let result = P::Host::from((self.policy, &mut filler))
                            .fill_host(host.columns(source.table), words);
                        match result {
                            Ok(()) => match FillWriterServicePort::filled(filler) {
                                Ok(validated) => Ok(buffers.bound(&validated)),
                                Err(table_err) => Err(FileRefusal::Table(table_err)),
                            },
                            Err(refusal) => Err(refusal),
                        }
                    }
                    None => Err(FileRefusal::Operator(OperatorFault::MissingInput)),
                },
                None => Err(FileRefusal::Operator(OperatorFault::MissingInput)),
            };
            let _old = results.0.insert(source, result);
        }
        results
    }
}
/// Copy a peer table into the target vocabulary.
pub(super) struct GroupCopyWriter<'a, P, W, S> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Exclusive loan of the worker’s table writer.
    buffers: &'a mut W,
    /// Source for the requested row projection.
    source: &'a S,
}
impl<'a, P, W, S> GroupCopyWriter<'a, P, W, S> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, buffers: &'a mut W, source: &'a S) -> Self {
        Self {
            policy,
            buffers,
            source,
        }
    }
}
impl<'a, P, W, S> From<(&'a P, &'a mut W, &'a S)> for GroupCopyWriter<'a, P, W, S> {
    fn from((policy, buffers, source): (&'a P, &'a mut W, &'a S)) -> Self {
        Self::with(policy, buffers, source)
    }
}
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
> GroupCopyServicePort<S> for GroupCopyWriter<'_, FileRelationsService<D, Tab, I>, W, S>
{
    fn copy_table_across_groups(
        &mut self,
        copy: &GroupTableCopy<'_, S::Table>,
        dst_dict: &mut Dictionary,
    ) -> S::Table {
        let reader = self.source.read(copy.src_table);
        let row_count = usize::from(reader.rows());
        let columns = Shape::as_ref(copy.shape);
        let prepared = self.buffers.prepare(copy.shape);
        let mut writer = self.buffers.write(&prepared, RowCount::from(row_count));
        if row_count == 0_usize {
            return writer.finish();
        }
        let width = columns.len();
        let mut row_cells = Vec::with_capacity(width);
        for row_idx in 0_usize..row_count {
            row_cells.clear();
            let rn = RowNumber::from(TableOrdinal::from_index(row_idx).0);
            for (col_idx, col) in columns.iter().enumerate() {
                let cn = ColumnNumber::from(TableOrdinal::from_index(col_idx).0);
                let cell = reader.cell(rn, cn);
                let translated = if col.kind == CellKind::Symbol {
                    self.policy.translate_symbol_cell(copy, cell, dst_dict)
                } else {
                    cell
                };
                row_cells.push(translated);
            }
            writer.row(&row_cells);
        }
        writer.finish()
    }
}
/// Validate or synthesize a catalog table.
pub(super) struct RelationWriter<'a, P, W> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Exclusive loan of the worker’s table writer.
    buffers: &'a mut W,
}
impl<'a, P, W> RelationWriter<'a, P, W> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, buffers: &'a mut W) -> Self {
        Self { policy, buffers }
    }
}
impl<'a, P, W> From<(&'a P, &'a mut W)> for RelationWriter<'a, P, W> {
    fn from((policy, buffers): (&'a P, &'a mut W)) -> Self {
        Self::with(policy, buffers)
    }
}
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
> RelationWriteServicePort<S> for RelationWriter<'_, FileRelationsService<D, Tab, I>, W>
{
    fn validate_and_bind_catalog_fill(
        &mut self,
        catalog: &CatalogSnapshot,
        meta: &CatalogFillMeta<'_>,
        slot: &S::Validated,
        words: &mut FillWordState<'_>,
    ) -> Result<S::Table, FileRefusal> {
        let buffers = &mut *self.buffers;
        let Some(info) = catalog.by_relation.get(&meta.relation) else {
            return Ok(buffers.bound(slot));
        };
        let mut words_bound = false;
        for (idx, (&kind, &col_name)) in info.kinds.iter().zip(info.column_names.iter()).enumerate()
        {
            let col_num = ColumnNumber::from(
                u32::try_from(idx).map_err(|_overflow| FileRefusal::OverBudget)?,
            );
            let (is_nonempty, fault) = {
                let raw_reader = buffers.raw(slot);
                let count = usize::from(raw_reader.rows());
                let nonempty = count > 0_usize;
                let cursor = raw_reader.column(col_num);
                let limit = u32::try_from(count).map_err(|_overflow| FileRefusal::OverBudget)?;
                let cells = (0..limit).map(|row| cursor.at(RowNumber::from(row)));
                let fault = self
                    .policy
                    .check_column_extent(kind, col_name, cells, meta.bounds)
                    .err();
                (nonempty, fault)
            };
            if kind == CellKind::Symbol && is_nonempty && !words_bound {
                if let WordBindingSlot::Vacant(bind) = buffers.reborrow().word_slot(slot) {
                    let map = self.policy.snapshot(
                        words.word_cache,
                        words.file_dict,
                        words.run_dict,
                        meta.reserved,
                    );
                    bind(map);
                }
                words_bound = true;
            }
            if let Some(provider_fault) = fault {
                return Err(FileRefusal::Provider {
                    language: meta.language.clone(),
                    relation: RelationName::from(<&str>::from(info.name).to_owned()),
                    fault: provider_fault,
                });
            }
        }
        Ok(buffers.bound(slot))
    }

    fn fill_engine_relation(
        &mut self,
        catalog: &CatalogSnapshot,
        req: EngineFillRequest<'_>,
        run_words: &mut Dictionary,
    ) -> EngineFillResult<S::Table> {
        let empty_shape = Shape::from(Vec::new());
        let shape = CapturedShape::from((catalog, req.relation))
            .0
            .unwrap_or(&empty_shape);
        let prepared = self.buffers.prepare(shape);
        let file_word = CellWord::from(u64::from(u32::from(req.file_id)));
        let empty_with_partial = |worker: &mut W, reason: &InputReadFailure| {
            let writer = worker.write(&prepared, RowCount::from(0_usize));
            let partial = PartialRead {
                relation: req.relation.into(),
                cause: PartialCause::from(reason.as_ref().to_owned()),
                lacking: Missing::Any,
            };
            EngineFillResult {
                table: writer.finish(),
                partial: EngineFillPartial::Partial(partial),
            }
        };
        let table = match req.kind {
            EngineRelationKind::File => match req.read {
                FileRead::Available { .. } | FileRead::Unreadable(_) => {
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word]);
                    writer.finish()
                }
                FileRead::Missing(reason) => return empty_with_partial(self.buffers, reason),
            },
            EngineRelationKind::Executable => match req.executable {
                Ok(perm) => {
                    let flag = u64::from(perm == ExecutablePermission::Executable);
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word, CellWord::from(flag)]);
                    writer.finish()
                }
                Err(failure) => return empty_with_partial(self.buffers, failure),
            },
            EngineRelationKind::Line => match req.read {
                FileRead::Available { bytes, .. } => {
                    let raw: &[u8] = bytes.into();
                    let line_count = usize::from(self.policy.count_lines(bytes));
                    let mut writer = self.buffers.write(&prepared, RowCount::from(line_count));
                    let mut start = 0_usize;
                    for (index, line) in raw.split_inclusive(|byte| *byte == b'\n').enumerate() {
                        let end =
                            start + usize::from(validation::line_length(FileBytes::from(line)));
                        let encoded = self.policy.line_cells(
                            bytes,
                            Count::from(index + 1_usize),
                            Count::from(start),
                            Count::from(end),
                            run_words,
                        );
                        writer.row(&[file_word, encoded.number, encoded.span, encoded.symbol]);
                        start += line.len();
                    }
                    writer.finish()
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    return empty_with_partial(self.buffers, reason);
                }
            },
            EngineRelationKind::LineCount => match req.read {
                FileRead::Available { bytes, .. } => {
                    let lines = u64::try_from(usize::from(self.policy.count_lines(bytes)))
                        .unwrap_or(u64::MAX);
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word, CellWord::from(lines)]);
                    writer.finish()
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    return empty_with_partial(self.buffers, reason);
                }
            },
            EngineRelationKind::ReadFailure => match req.read {
                FileRead::Available { .. } => {
                    let writer = self.buffers.write(&prepared, RowCount::from(0_usize));
                    writer.finish()
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    let sym = self
                        .policy
                        .dictionaries
                        .intern(run_words, TextBytes::from(reason.as_ref().as_bytes()));
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[
                        file_word,
                        CellWord::from(u64::from(u32::from(sym))),
                        CellWord::from(0_u64),
                    ]);
                    writer.finish()
                }
            },
        };
        EngineFillResult {
            table,
            partial: EngineFillPartial::Whole,
        }
    }
}
/// Read the named schemas of one claimed file.
pub(super) struct NamedRelationWriter<'a, P, W, F> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Exclusive loan of the worker’s table writer.
    buffers: &'a mut W,
    /// File model selected by the language reader.
    facts: &'a mut F,
}
impl<'a, P, W, F> NamedRelationWriter<'a, P, W, F> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, buffers: &'a mut W, facts: &'a mut F) -> Self {
        Self {
            policy,
            buffers,
            facts,
        }
    }
}
impl<'a, P, W, F> From<(&'a P, &'a mut W, &'a mut F)> for NamedRelationWriter<'a, P, W, F> {
    fn from((policy, buffers, facts): (&'a P, &'a mut W, &'a mut F)) -> Self {
        Self::with(policy, buffers, facts)
    }
}
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    F: FactAccess,
    S: Tables,
> NamedReadServicePort<S> for NamedRelationWriter<'_, FileRelationsService<D, Tab, I>, W, F>
{
    fn read_named_tables(
        &mut self,
        ctx: &NamedReadContext<'_>,
        state: &mut NamedReadBuffers<'_>,
    ) -> NamedReadResult<S::Table> {
        let mut out = NamedReadResult::default();
        if ctx.schemas.is_empty() {
            return out;
        }
        let mut fillers = Vec::with_capacity(ctx.schemas.len());
        for schema in ctx.schemas {
            let shape = self.policy.named_shape(schema);
            let prepared = self.buffers.prepare(&shape);
            fillers.push(self.buffers.write_filled(&prepared));
        }
        let request = NamedRequest {
            relations: ctx.schemas,
            words: state.named_words,
        };
        let answers = {
            let mut sinks = fillers.iter_mut().collect::<Vec<_>>();
            F::Named::from((&mut *self.facts, sinks.as_mut_slice())).named(request)
        };
        if answers.0.len() != ctx.schemas.len() {
            for schema in ctx.schemas {
                let rel_name = RelationName::from(<&str>::from(schema.name).to_owned());
                out.errors.push(NamedEntry {
                    relation: rel_name.clone(),
                    value: FileRefusal::Relation {
                        relation: rel_name,
                        cause: PartialCause::from(WRONG_NAMED_TABLE_COUNT.to_owned()),
                    },
                });
            }
            return out;
        }
        for ((schema, filler), answer) in ctx.schemas.iter().zip(fillers).zip(answers.0) {
            let rel_name = RelationName::from(<&str>::from(schema.name).to_owned());
            if out.record(&rel_name, answer) == Presence::Absent {
                continue;
            }
            let finish = || -> Result<S::Table, FileRefusal> {
                let buffers = &mut *self.buffers;
                let validated = FillWriterServicePort::filled(filler).map_err(|table_err| {
                    FileRefusal::Fill {
                        relation: rel_name.clone(),
                        error: table_err,
                    }
                })?;
                let mut words_bound = false;
                for (idx, col) in schema.columns.iter().enumerate() {
                    let col_num = ColumnNumber::from(
                        u32::try_from(idx).map_err(|_overflow| FileRefusal::OverBudget)?,
                    );
                    let (nonempty, fault) = {
                        let raw_reader = buffers.raw(&validated);
                        let count = usize::from(raw_reader.rows());
                        let nonempty = count > 0_usize;
                        let cursor = raw_reader.column(col_num);
                        let limit =
                            u32::try_from(count).map_err(|_overflow| FileRefusal::OverBudget)?;
                        let cells = (0..limit).map(|row| cursor.at(RowNumber::from(row)));
                        let fault = self
                            .policy
                            .check_column_extent(col.kind, col.name, cells, ctx.bounds)
                            .err();
                        (nonempty, fault)
                    };
                    if col.kind == CellKind::Symbol && nonempty && !words_bound {
                        if let WordBindingSlot::Vacant(bind) =
                            buffers.reborrow().word_slot(&validated)
                        {
                            let map = self.policy.snapshot(
                                state.named_cache,
                                state.named_words,
                                state.run_words,
                                state.reserved,
                            );
                            bind(map);
                        }
                        words_bound = true;
                    }
                    if let Some(found) = fault {
                        return Err(FileRefusal::Provider {
                            language: ctx.language.clone(),
                            relation: rel_name.clone(),
                            fault: found,
                        });
                    }
                }
                Ok(buffers.bound(&validated))
            };
            match finish() {
                Ok(value) => out.tables.push(NamedEntry {
                    relation: rel_name,
                    value,
                }),
                Err(value) => out.errors.push(NamedEntry {
                    relation: rel_name,
                    value,
                }),
            }
        }
        out
    }
}

impl From<FileDictionaryPoint> for PointName {
    fn from(value: FileDictionaryPoint) -> Self {
        match value {
            FileDictionaryPoint::Snapshot => {
                const { instrumentation::point_literal(super::constants::POINT_MAP) }
            }
        }
    }
}
