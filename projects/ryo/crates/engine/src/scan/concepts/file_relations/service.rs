//! Word-translation caching, column extent checks, engine relation
//! filling, host table loading, and named relation reads.
use super::types::ExtentBounds;
use super::types::TranslationPoint;
use super::types::{
    CatalogFillMeta, CatalogSnapshot, EngineFillRequest, EngineFillResult, EngineRelationKind,
    FillWordState, GroupTableCopy, NamedEntry, NamedReadBuffers, NamedReadContext, NamedReadResult,
    PackedHostTable, WordTranslationCache,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::constants::WRONG_NAMED_TABLE_COUNT;
use crate::scan::errors::ProviderFault;
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::FileBytes;
use ryo_relations::catalog::types::NameRef;

use crate::scan::types::PartialRead;
use crate::scan::types::{ExecutablePermission, FileRead, HostSource, InputReadFailure};
use instrumentation::Instruments;
use instrumentation::PointName;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;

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
use std::collections::BTreeMap;

#[cfg(test)]
use super::interface::JobHostServicePort;
use super::interface::{
    FileRelationsServicePort, GroupCopyServicePort, HostFillServicePort, NamedReadServicePort,
    RelationWriteServicePort, SharedHostServicePort,
};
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
    dictionaries: D,
    table: Tab,
    instruments: I,
}
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments> FileRelationsService<D, Tab, I> {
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
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
    type Dictionaries = D;
    fn dictionaries(&self) -> &D {
        &self.dictionaries
    }
    fn clear_file(&self, cache: &mut WordTranslationCache) {
        cache.own_words.clear();
        if cache.own_words.capacity() > crate::scan::constants::SOFT_CAP_OWN_WORD_CACHE {
            cache
                .own_words
                .shrink_to(crate::scan::constants::SOFT_CAP_OWN_WORD_CACHE);
        }
    }

    fn clear_all(&self, cache: &mut WordTranslationCache) {
        cache.base_snapshot = None;
        cache.base_words.clear();
        if cache.base_words.capacity() > crate::scan::constants::SOFT_CAP_BASE_WORD_CACHE {
            cache
                .base_words
                .shrink_to(crate::scan::constants::SOFT_CAP_BASE_WORD_CACHE);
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
            .measure(TranslationPoint::Snapshot.into(), || {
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
        = NamedWriter<'a, Self, W, F>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'a;
}
/// Intern one host table into its selected column sink.
pub(super) struct HostWriter<'a, P, T> {
    policy: &'a P,
    fill: &'a mut T,
}
impl<'a, P, T> HostWriter<'a, P, T> {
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
            self.policy.translate_host(column, words, &mut cells);
            self.fill.column(cells);
        }
        Ok(())
    }
}
/// Prepare packed tables for all workers.
pub(super) struct SharedHostWriter<'a, P, S, H> {
    policy: &'a P,
    store: &'a mut S,
    suppliers: &'a [H],
}
impl<'a, P, S, H> SharedHostWriter<'a, P, S, H> {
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
    ) -> BTreeMap<HostSource, Result<PackedHostTable<S::Packed>, FileRefusal>> {
        let store = &mut *self.store;
        let mut results: BTreeMap<HostSource, Result<PackedHostTable<S::Packed>, FileRefusal>> =
            BTreeMap::new();
        for &source in referenced {
            if results.contains_key(&source) {
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let result = match self.suppliers.get(supplier_idx) {
                Some(host) => match host.shapes().get(table_idx) {
                    Some(shape) => {
                        let prepared = store.prepare(shape);
                        let mut filler = store.write_filled(&prepared);
                        match host.columns(source.table).map(|columns| {
                            for column in columns {
                                let mut cells = filler.take();
                                self.policy.translate_host(column, words, &mut cells);
                                filler.column(cells);
                            }
                        }) {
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
            let _old = results.insert(source, result);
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
    ) -> BTreeMap<HostSource, Result<S::Table, FileRefusal>> {
        let buffers = &mut *self.buffers;
        let mut results: BTreeMap<HostSource, Result<S::Table, FileRefusal>> = BTreeMap::new();
        for &source in referenced {
            if results.contains_key(&source) {
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let result = match self.suppliers.get(supplier_idx) {
                Some(host) => match host.shapes().get(table_idx) {
                    Some(shape) => {
                        let prepared = buffers.prepare(shape);
                        let mut filler = buffers.write_filled(&prepared);
                        match P::Host::from((self.policy, &mut filler))
                            .fill_host(host.columns(source.table), words)
                        {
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
            let _old = results.insert(source, result);
        }
        results
    }
}
/// Copy a peer table into the target vocabulary.
pub(super) struct GroupCopyWriter<'a, P, W, S> {
    policy: &'a P,
    buffers: &'a mut W,
    source: &'a S,
}
impl<'a, P, W, S> GroupCopyWriter<'a, P, W, S> {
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
            let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
            for (col_idx, col) in columns.iter().enumerate() {
                let cn = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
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
    policy: &'a P,
    buffers: &'a mut W,
}
impl<'a, P, W> RelationWriter<'a, P, W> {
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
            let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let (is_nonempty, fault) = {
                let raw_reader = buffers.raw(slot);
                let count = usize::from(raw_reader.rows());
                let nonempty = count > 0_usize;
                let cursor = raw_reader.column(col_num);
                let cells = (0_usize..count)
                    .map(|idx| cursor.at(RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX))));
                let fault = self
                    .policy
                    .check_column_extent(kind, col_name, cells, meta.bounds)
                    .err();
                (nonempty, fault)
            };
            if kind == CellKind::Symbol && is_nonempty && !words_bound {
                let map = self.policy.snapshot(
                    words.word_cache,
                    words.file_dict,
                    words.run_dict,
                    meta.reserved,
                );
                if let WordBindingSlot::Vacant(bind) = buffers.reborrow().word_slot(slot) {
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
        let shape = CatalogView::from((catalog, req.relation))
            .shape
            .unwrap_or(&empty_shape);
        let prepared = self.buffers.prepare(shape);
        let file_word = CellWord::from(u64::from(u32::from(req.file_id)));
        let empty_with_partial = |worker: &mut W, reason: &InputReadFailure| {
            let writer = worker.write(&prepared, RowCount::from(0_usize));
            let partial = PartialRead::catalog(
                req.relation,
                PartialCause::from(reason.as_ref().to_owned()),
                Missing::Any,
            );
            EngineFillResult {
                table: writer.finish(),
                partial: Some(partial),
            }
        };
        match req.kind {
            EngineRelationKind::File => match req.read {
                FileRead::Available { .. } | FileRead::Unreadable(_) => {
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                FileRead::Missing(reason) => empty_with_partial(self.buffers, reason),
            },
            EngineRelationKind::Executable => match req.executable {
                Ok(perm) => {
                    let flag = u64::from(perm == ExecutablePermission::Executable);
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word, CellWord::from(flag)]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                Err(failure) => empty_with_partial(self.buffers, failure),
            },
            EngineRelationKind::Line => match req.read {
                FileRead::Available { bytes, .. } => EngineFillResult {
                    table: {
                        let raw: &[u8] = bytes.into();
                        let line_count = usize::from(self.policy.count_lines(bytes));
                        let mut writer = self.buffers.write(&prepared, RowCount::from(line_count));
                        let mut push_line = |line_num: Count, start: Count, end: Count| {
                            let start_idx = usize::from(start);
                            let end_idx = usize::from(end);
                            let line_slice = raw.get(start_idx..end_idx).unwrap_or(&[]);
                            let sym = if core::str::from_utf8(line_slice).is_ok() {
                                self.policy
                                    .dictionaries
                                    .intern(run_words, TextBytes::from(line_slice))
                            } else {
                                let normalized = String::from_utf8_lossy(line_slice);
                                self.policy
                                    .dictionaries
                                    .intern(run_words, TextBytes::from(normalized.as_bytes()))
                            };
                            let span_start = u32::try_from(start_idx).unwrap_or(u32::MAX);
                            let span_end = u32::try_from(end_idx).unwrap_or(u32::MAX);
                            let span_word = (u64::from(span_start) << 32_u32) | u64::from(span_end);
                            let line_word =
                                u64::try_from(usize::from(line_num)).unwrap_or(u64::MAX);
                            writer.row(&[
                                file_word,
                                CellWord::from(line_word),
                                CellWord::from(span_word),
                                CellWord::from(u64::from(u32::from(sym))),
                            ]);
                        };
                        let mut line_start = 0_usize;
                        let mut line_num = 1_usize;
                        for (idx, &byte) in raw.iter().enumerate() {
                            if byte == b'\n' {
                                let line_end =
                                    if idx > line_start && raw.get(idx - 1_usize) == Some(&b'\r') {
                                        idx - 1_usize
                                    } else {
                                        idx
                                    };
                                push_line(
                                    Count::from(line_num),
                                    Count::from(line_start),
                                    Count::from(line_end),
                                );
                                line_num = line_num.saturating_add(1_usize);
                                line_start = idx + 1_usize;
                            }
                        }
                        if line_start < raw.len() {
                            push_line(
                                Count::from(line_num),
                                Count::from(line_start),
                                Count::from(raw.len()),
                            );
                        }
                        writer.finish()
                    },
                    partial: None,
                },
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    empty_with_partial(self.buffers, reason)
                }
            },
            EngineRelationKind::LineCount => match req.read {
                FileRead::Available { bytes, .. } => {
                    let lines = u64::try_from(usize::from(self.policy.count_lines(bytes)))
                        .unwrap_or(u64::MAX);
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word, CellWord::from(lines)]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    empty_with_partial(self.buffers, reason)
                }
            },
            EngineRelationKind::ReadFailure => match req.read {
                FileRead::Available { .. } => {
                    let writer = self.buffers.write(&prepared, RowCount::from(0_usize));
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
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
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
            },
        }
    }
}
/// Read the named schemas of one claimed file.
pub(super) struct NamedWriter<'a, P, W, F> {
    policy: &'a P,
    buffers: &'a mut W,
    facts: &'a mut F,
}
impl<'a, P, W, F> NamedWriter<'a, P, W, F> {
    pub(super) fn with(policy: &'a P, buffers: &'a mut W, facts: &'a mut F) -> Self {
        Self {
            policy,
            buffers,
            facts,
        }
    }
}
impl<'a, P, W, F> From<(&'a P, &'a mut W, &'a mut F)> for NamedWriter<'a, P, W, F> {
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
> NamedReadServicePort<S> for NamedWriter<'_, FileRelationsService<D, Tab, I>, W, F>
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
        if answers.len() != ctx.schemas.len() {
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
        for ((schema, filler), answer) in ctx.schemas.iter().zip(fillers).zip(answers) {
            let rel_name = RelationName::from(<&str>::from(schema.name).to_owned());
            let rows_status = match answer {
                Ok(status) => status,
                Err(err) => {
                    out.errors.push(NamedEntry {
                        relation: rel_name.clone(),
                        value: FileRefusal::Relation {
                            relation: rel_name,
                            cause: PartialCause::from(err.to_string()),
                        },
                    });
                    continue;
                }
            };
            if let FileRows::Partial(message) = rows_status {
                out.partials.push(NamedEntry {
                    relation: rel_name.clone(),
                    value: PartialRead::named(
                        rel_name.clone(),
                        PartialCause::from(message.as_ref().to_owned()),
                        Missing::Any,
                    ),
                });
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
                    let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
                    let (nonempty, fault) = {
                        let raw_reader = buffers.raw(&validated);
                        let count = usize::from(raw_reader.rows());
                        let nonempty = count > 0_usize;
                        let cursor = raw_reader.column(col_num);
                        let cells = (0_usize..count).map(|idx| {
                            cursor.at(RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
                        });
                        let fault = self
                            .policy
                            .check_column_extent(col.kind, col.name, cells, ctx.bounds)
                            .err();
                        (nonempty, fault)
                    };
                    if col.kind == CellKind::Symbol && nonempty && !words_bound {
                        let map = self.policy.snapshot(
                            state.named_cache,
                            state.named_words,
                            state.run_words,
                            state.reserved,
                        );
                        if let WordBindingSlot::Vacant(bind) =
                            buffers.reborrow().word_slot(&validated)
                        {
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
                Ok(table) => {
                    out.tables.push(NamedEntry {
                        relation: rel_name,
                        value: table,
                    });
                }
                Err(refusal) => {
                    out.errors.push(NamedEntry {
                        relation: rel_name,
                        value: refusal,
                    });
                }
            }
        }
        out
    }
}

impl From<TranslationPoint> for PointName {
    fn from(value: TranslationPoint) -> Self {
        match value {
            TranslationPoint::Snapshot => {
                const { instrumentation::point_literal(super::constants::POINT_MAP) }
            }
        }
    }
}
