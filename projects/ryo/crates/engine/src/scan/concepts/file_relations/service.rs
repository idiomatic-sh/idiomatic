//! Word-translation caching, column extent checks, engine relation
//! filling, host table loading, and named relation reads.
use super::types::{
    CatalogFillMeta, CatalogSnapshot, EngineFillRequest, EngineFillResult, EngineRelationKind,
    ExtentBounds, FillWordState, GroupTableCopy, NamedEntry, NamedReadBuffers, NamedReadContext,
    NamedReadResult, PackedHostTable, WordTranslationCache,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::constants::{FILE_COLUMN_NAME, NULL_WORD, WRONG_NAMED_TABLE_COUNT};
use crate::scan::errors::{FileRefusal, PartialCause, ProviderFault};
use crate::scan::types::AbsentWord;
use crate::scan::types::PartialRead;
use crate::scan::types::{ExecutablePermission, FileBytes, FileRead, HostSource, InputReadFailure};
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;

use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::types::WordBindingSlot;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::NodeId;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextBytes, TextCount, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, Half, PackedColumn, ReservedWords, RowCount,
    RowNumber, ShapeColumn, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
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
impl<T> Default for NamedReadResult<T> {
    fn default() -> Self {
        Self {
            tables: Vec::new(),
            errors: Vec::new(),
            partials: Vec::new(),
        }
    }
}

/// Validates every cell of one column against `bounds`.
#[must_use = "Return a Provider refusal whenever a ProviderFault is detected."]
pub(crate) fn check_column_extent<R>(
    kind: CellKind,
    col_name: NameRef<'_>,
    reader: &R,
    column: ColumnNumber,
    bounds: ExtentBounds,
) -> Option<ProviderFault>
where
    R: TableColumns,
{
    let row_count = usize::from(reader.rows());
    let home = u64::from(u32::from(bounds.home));
    let elem_limit = u64::try_from(usize::from(bounds.elements)).unwrap_or(u64::MAX);
    let byte_limit = u64::try_from(usize::from(bounds.bytes)).unwrap_or(u64::MAX);
    let diag_base = u64::from(u32::from(NodeId::DIAGNOSTIC_BASE));
    let absent_span = (u64::from(u32::from(ByteSpan::NO_SPAN.start)) << 32_u32)
        | u64::from(u32::from(ByteSpan::NO_SPAN.end));
    let col_str: &str = col_name.into();
    let cursor = reader.column(column);
    match kind {
        CellKind::Node => {
            for row_idx in 0_usize..row_count {
                let raw = u64::from(
                    cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                );
                if raw == NULL_WORD {
                    continue;
                }
                if (raw >> 32_u32) != home {
                    return Some(ProviderFault::NodeOfAnotherFile);
                }
                let local = raw & u64::from(u32::MAX);
                if local < diag_base && local >= elem_limit {
                    return Some(ProviderFault::NodeOutsideTable);
                }
            }
            None
        }
        CellKind::Span => {
            for row_idx in 0_usize..row_count {
                let raw = u64::from(
                    cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                );
                if raw == NULL_WORD || raw == absent_span {
                    continue;
                }
                let start = raw >> 32_u32;
                let end = raw & u64::from(u32::MAX);
                if end < start || end > byte_limit {
                    return Some(ProviderFault::SpanOutsideFile);
                }
            }
            None
        }
        CellKind::File if col_str == FILE_COLUMN_NAME => {
            for row_idx in 0_usize..row_count {
                let raw = u64::from(
                    cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                );
                if raw != NULL_WORD && raw != home {
                    return Some(ProviderFault::FileNotVisited);
                }
            }
            None
        }
        CellKind::File | CellKind::Symbol | CellKind::Number | CellKind::Flag => None,
    }
}

/// Counts lines in a file byte slice: number of `\n` plus one if the last byte is not `\n`.
#[must_use = "Write the computed line count into the engine line-count relation."]
pub(crate) fn count_lines(bytes: FileBytes<'_>) -> Count {
    let raw: &[u8] = bytes.into();
    let mut newlines = 0_usize;
    for &byte in raw {
        if byte == b'\n' {
            newlines += 1_usize;
        }
    }
    let trailing = usize::from(raw.last().is_some_and(|&byte| byte != b'\n'));
    Count::from(newlines.saturating_add(trailing))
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
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments> FileRelationsService<D, Tab, I> {
    /// Translates one `Symbol` cell word from `copy.src_dict` into `dst_dict`, remapping the absent sentinel.
    fn translate_symbol_cell<T>(
        &self,
        copy: &GroupTableCopy<'_, T>,
        cell: CellWord,
        dst_dict: &mut Dictionary,
    ) -> CellWord {
        let raw = u64::from(cell);
        if raw == NULL_WORD {
            return cell;
        }
        let Ok(src_u32) = u32::try_from(raw) else {
            return CellWord::from(NULL_WORD);
        };
        let src_id = TextId::from(src_u32);
        if copy.src_absent == AbsentWord::Known(src_id) {
            return match copy.dst_absent {
                AbsentWord::Known(dst_id) => CellWord::from(u64::from(u32::from(dst_id))),
                AbsentWord::Missing => CellWord::from(NULL_WORD),
            };
        }
        let dst_id = self
            .dictionaries
            .intern(dst_dict, TextBytes::from(&copy.src_dict[src_id]));
        CellWord::from(u64::from(u32::from(dst_id)))
    }
}
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments> FileRelationsServicePort
    for FileRelationsService<D, Tab, I>
{
    type Dictionaries = D;
    fn dictionaries(&self) -> &D {
        &self.dictionaries
    }
    /// Clears only the per-file own-word suffix while retaining the cached frozen base prefix,
    /// shrinking oversized file-local buffers back to soft caps.
    fn clear_file(&self, cache: &mut WordTranslationCache) {
        cache.own_words.clear();
        if cache.own_words.capacity() > crate::scan::constants::SOFT_CAP_OWN_WORD_CACHE {
            cache
                .own_words
                .shrink_to(crate::scan::constants::SOFT_CAP_OWN_WORD_CACHE);
        }
    }

    /// Clears both base and per-file cached translations when the destination run dictionary resets,
    /// shrinking oversized buffers back to soft caps.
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
    /// Builds the table [`Shape`] of a language-declared [`FileRelation`].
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

    /// Synchronizes cached translations with `file_dict` and builds an immutable [`WordMap`]
    /// snapshot for one validated fill slot.
    fn snapshot(
        &self,
        cache: &mut WordTranslationCache,
        file_dict: &Dictionary,
        run_dict: &mut Dictionary,
        reserved: &ReservedWords,
    ) -> WordMap {
        self.instruments.measure(
            const { instrumentation::point_literal(super::constants::POINT_MAP) },
            || {
                let base = file_dict.as_ref();
                let base_len = u64::from(TextCount::from(base));
                let same_base = match &cache.base_snapshot {
                    Some(prev) => BodyMatch::from((prev, base)) == BodyMatch::Shared,
                    None => false,
                };
                if !same_base {
                    cache.base_words.clear();
                    cache
                        .base_words
                        .reserve(usize::try_from(base_len).unwrap_or(0_usize));
                    for offset in 0_u64..base_len {
                        let id = TextId::from(u32::try_from(offset).unwrap_or(u32::MAX));
                        let run_id = self
                            .dictionaries
                            .intern(run_dict, TextBytes::from(&base[id]));
                        cache.base_words.push(Half::from(u32::from(run_id)));
                    }
                    cache.base_snapshot = Some(base.clone());
                    cache.own_words.clear();
                }
                let end = u64::from(TextCount::from(file_dict));
                let next_start =
                    base_len.saturating_add(u64::try_from(cache.own_words.len()).unwrap_or(0));
                if end > next_start {
                    for offset in next_start..end {
                        let id = TextId::from(u32::try_from(offset).unwrap_or(u32::MAX));
                        let run_id = self
                            .dictionaries
                            .intern(run_dict, TextBytes::from(&file_dict[id]));
                        cache.own_words.push(Half::from(u32::from(run_id)));
                    }
                }
                let mut map = self
                    .table
                    .word_map(WordRenumbering(&cache.base_words), reserved.clone());
                for (idx, &run_half) in cache.own_words.iter().enumerate() {
                    let file_offset = base_len.saturating_add(u64::try_from(idx).unwrap_or(0_u64));
                    self.table.own(
                        &mut map,
                        CellWord::from(file_offset),
                        CellWord::from(u64::from(u32::from(run_half))),
                    );
                }
                map
            },
        )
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
/// Bind the selected resources for hostfill operations.
pub(super) struct HostWriter<'a, P, T> {
    policy: &'a P,
    fill: &'a mut T,
}
impl<'a, P, T> From<(&'a P, &'a mut T)> for HostWriter<'a, P, T> {
    fn from((policy, fill): (&'a P, &'a mut T)) -> Self {
        Self { policy, fill }
    }
}
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments, T: TableFillServicePort>
    HostFillServicePort for HostWriter<'_, FileRelationsService<D, Tab, I>, T>
{
    /// Fill the selected host columns with this worker's dictionary numbering.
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
            cells.clear();
            cells.reserve(column.len());
            for value in column {
                cells.push(match value {
                    HostValue::Word(word) => word,
                    HostValue::Text(text) => CellWord::from(u64::from(u32::from(
                        self.policy.dictionaries.intern(words, text),
                    ))),
                });
            }
            self.fill.column(cells);
        }
        Ok(())
    }
}
/// Bind the selected resources for sharedhost operations.
pub(super) struct SharedHostWriter<'a, P, S, H> {
    policy: &'a P,
    store: &'a mut S,
    suppliers: &'a [H],
}
impl<'a, P, S, H> From<(&'a P, &'a mut S, &'a [H])> for SharedHostWriter<'a, P, S, H> {
    fn from((policy, store, suppliers): (&'a P, &'a mut S, &'a [H])) -> Self {
        Self {
            policy,
            store,
            suppliers,
        }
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
    /// Materializes and packs each unique [`HostSource`] in `referenced` once into sendable
    /// `S::Packed` tables, interning text into `words` so every worker shares exact `TextId`s and
    /// cell buffers without repeating `HostTablesServicePort::columns`.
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
                        match HostWriter::from((self.policy, &mut filler))
                            .fill_host(host.columns(source.table), words)
                        {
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
/// Bind the selected resources for jobhost operations.
pub(super) struct JobHostWriter<'a, P, W, H> {
    policy: &'a P,
    buffers: &'a mut W,
    suppliers: &'a [H],
}
#[cfg(test)]
impl<'a, P, W, H> From<(&'a P, &'a mut W, &'a [H])> for JobHostWriter<'a, P, W, H> {
    fn from((policy, buffers, suppliers): (&'a P, &'a mut W, &'a [H])) -> Self {
        Self {
            policy,
            buffers,
            suppliers,
        }
    }
}
#[cfg(test)]
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    H: HostTablesServicePort,
    S: Tables,
> JobHostServicePort<S> for JobHostWriter<'_, FileRelationsService<D, Tab, I>, W, H>
{
    /// Fills only the [`HostSource`] tables referenced by this worker job, retaining per-source
    /// refusals for dependent bindings without aborting unrelated bindings.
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
                        match HostWriter::from((self.policy, &mut filler))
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
/// Bind the selected resources for groupcopy operations.
pub(super) struct GroupCopyWriter<'a, P, W, S> {
    policy: &'a P,
    buffers: &'a mut W,
    source: &'a S,
}
impl<'a, P, W, S> From<(&'a P, &'a mut W, &'a S)> for GroupCopyWriter<'a, P, W, S> {
    fn from((policy, buffers, source): (&'a P, &'a mut W, &'a S)) -> Self {
        Self {
            policy,
            buffers,
            source,
        }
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
    /// Copies an already-filled table into another group's buffers, translating `Symbol` cells
    /// from the source group's dictionary into the destination group's dictionary without re-filling.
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
/// Bind the selected resources for relationwrite operations.
pub(super) struct RelationWriter<'a, P, W> {
    policy: &'a P,
    buffers: &'a mut W,
}
impl<'a, P, W> From<(&'a P, &'a mut W)> for RelationWriter<'a, P, W> {
    fn from((policy, buffers): (&'a P, &'a mut W)) -> Self {
        Self { policy, buffers }
    }
}
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    S: Tables,
> RelationWriter<'_, FileRelationsService<D, Tab, I>, W>
{
    /// Populates the on-demand `filesystem.line` table for `bytes`, stripping LF and CRLF endings.
    fn fill_lines_table(
        &mut self,
        file_word: CellWord,
        bytes: FileBytes<'_>,
        prepared: &S::Prepared,
        run_words: &mut Dictionary,
    ) -> S::Table {
        let raw: &[u8] = bytes.into();
        let line_count = usize::from(count_lines(bytes));
        let mut writer = self.buffers.write(prepared, RowCount::from(line_count));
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
            let line_word = u64::try_from(usize::from(line_num)).unwrap_or(u64::MAX);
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
                let line_end = if idx > line_start && raw.get(idx - 1_usize) == Some(&b'\r') {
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
    }
    /// Writes an empty engine table together with a catalog [`PartialRead`].
    fn empty_with_partial(
        &mut self,
        prepared: &S::Prepared,
        relation: Relation,
        reason: &InputReadFailure,
    ) -> EngineFillResult<S::Table> {
        let writer = self.buffers.write(prepared, RowCount::from(0_usize));
        let partial = PartialRead::catalog(
            relation,
            PartialCause::from(reason.as_ref().to_owned()),
            Missing::Any,
        );
        EngineFillResult {
            table: writer.finish(),
            partial: Some(partial),
        }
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
    /// Validates a validated catalog relation fill, binding symbol words on the first nonempty `Symbol`
    /// column and preserving interning before any subsequent extent fault.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Provider`] when any `Node`, `Span`, or `File` column violates `bounds`.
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
                let nonempty = usize::from(raw_reader.rows()) > 0_usize;
                let fault = check_column_extent(kind, col_name, &raw_reader, col_num, meta.bounds);
                (nonempty, fault)
            };
            if kind == CellKind::Symbol && is_nonempty && !words_bound {
                let map = self.policy.snapshot(
                    words.word_cache,
                    words.file_dict,
                    words.run_dict,
                    meta.reserved,
                );
                if let WordBindingSlot::Vacant(bind) = buffers.word_slot(slot) {
                    self.policy.instruments.measure(
                        const { instrumentation::point_literal(super::constants::POINT_BIND) },
                        || bind(map),
                    );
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

    /// Synthesizes one built-in engine filesystem relation for the visited file.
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
                FileRead::Missing(reason) => {
                    self.empty_with_partial(&prepared, req.relation, reason)
                }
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
                Err(failure) => self.empty_with_partial(&prepared, req.relation, failure),
            },
            EngineRelationKind::Line => match req.read {
                FileRead::Available { bytes, .. } => EngineFillResult {
                    table: self.fill_lines_table(file_word, bytes, &prepared, run_words),
                    partial: None,
                },
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    self.empty_with_partial(&prepared, req.relation, reason)
                }
            },
            EngineRelationKind::LineCount => match req.read {
                FileRead::Available { bytes, .. } => {
                    let lines = u64::try_from(usize::from(count_lines(bytes))).unwrap_or(u64::MAX);
                    let mut writer = self.buffers.write(&prepared, RowCount::from(1_usize));
                    writer.row(&[file_word, CellWord::from(lines)]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    self.empty_with_partial(&prepared, req.relation, reason)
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
/// Bind the selected resources for namedread operations.
pub(super) struct NamedWriter<'a, P, W, F> {
    policy: &'a P,
    buffers: &'a mut W,
    facts: &'a mut F,
}
impl<'a, P, W, F> From<(&'a P, &'a mut W, &'a mut F)> for NamedWriter<'a, P, W, F> {
    fn from((policy, buffers, facts): (&'a P, &'a mut W, &'a mut F)) -> Self {
        Self {
            policy,
            buffers,
            facts,
        }
    }
}
impl<
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
    W: WorkerWriteServicePort<Store = S>,
    F: FactAccess,
    S: Tables,
> NamedWriter<'_, FileRelationsService<D, Tab, I>, W, F>
{
    /// Validates one named relation filler against `ctx.bounds`, binding words on its first symbol column.
    fn finish_named_schema(
        &mut self,
        schema: &FileRelation,
        rel_name: RelationName,
        filler: S::Filler,
        ctx: &NamedReadContext<'_>,
        state: &mut NamedReadBuffers<'_>,
    ) -> Result<S::Table, FileRefusal> {
        let buffers = &mut *self.buffers;
        let validated =
            FillWriterServicePort::filled(filler).map_err(|table_err| FileRefusal::Fill {
                relation: rel_name.clone(),
                error: table_err,
            })?;
        let mut words_bound = false;
        for (idx, col) in schema.columns.iter().enumerate() {
            let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let (nonempty, fault) = {
                let raw_reader = buffers.raw(&validated);
                let nonempty = usize::from(raw_reader.rows()) > 0_usize;
                let fault =
                    check_column_extent(col.kind, col.name, &raw_reader, col_num, ctx.bounds);
                (nonempty, fault)
            };
            if col.kind == CellKind::Symbol && nonempty && !words_bound {
                let map = self.policy.snapshot(
                    state.named_cache,
                    state.named_words,
                    state.run_words,
                    state.reserved,
                );
                if let WordBindingSlot::Vacant(bind) = buffers.word_slot(&validated) {
                    self.policy.instruments.measure(
                        const { instrumentation::point_literal(super::constants::POINT_BIND) },
                        || bind(map),
                    );
                }
                words_bound = true;
            }
            if let Some(found) = fault {
                return Err(FileRefusal::Provider {
                    language: ctx.language.clone(),
                    relation: rel_name,
                    fault: found,
                });
            }
        }
        Ok(buffers.bound(&validated))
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
    /// Reads all surviving language-declared named relations once in name order, retaining separate
    /// results, errors, and partials per schema.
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
            match self.finish_named_schema(schema, rel_name.clone(), filler, ctx, state) {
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
