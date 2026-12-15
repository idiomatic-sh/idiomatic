// ignore: idiomatic.arch/file-length - Cohesive per-file relation service combining CatalogSnapshot capture, word-translation caching, column extent checks, engine/host table loading, and named relation reads.

//! Catalog snapshot capture, word-translation caching, column extent checks, engine relation
//! filling, host table loading, and named relation reads.

use super::interface::HostTables;
use super::types::{
    CatalogFillMeta, CatalogRelationInfo, CatalogSnapshot, EngineFillRequest, EngineFillResult,
    EngineRelationKind, ExtentBounds, FillWordState, GroupTableCopy, NamedEntry, NamedReadBuffers,
    NamedReadContext, NamedReadResult, PackedHostTable, WordTranslationCache,
};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::constants::{FILE_COLUMN_NAME, NULL_WORD, WRONG_NAMED_TABLE_COUNT};
use crate::scan::errors::{FileRefusal, PartialCause, ProviderFault};
use crate::scan::types::{ExecutablePermission, FileBytes, FileRead, HostSource, InputReadFailure};
use rustc_hash::FxHashMap;
use ryo_language::{FileRelation, FileRows, NamedRequest};
use ryo_operators::FileBuffers;
use ryo_relations::{
    DIAGNOSTIC_BASE,
    catalog::interface::Catalog,
    catalog::interface::RelationsItem as _,
    catalog::types::{
        Expansions, FactForm, FilesystemExecutable, FilesystemFile, FilesystemLine,
        FilesystemLineCount, FilesystemReadFailure, NameRef, NodeExtent, Relation, RowScope,
        TreeReading,
    },
    description::types::RelationName,
    row_writer::types::Missing,
};
use ryo_symbols::{
    intern::types::Dictionary,
    lookup::types::{BodyMatch, TextBytes, TextId},
};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{
            CellKind, CellWord, ColumnName, Count, Half, PackedColumn, ReservedWords, RowCount,
            RowNumber, ShapeColumn, WordMap, WordRenumbering,
        },
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use std::collections::BTreeMap;

/// Classifies an engine filesystem relation from its typed catalog item and column kinds
/// without naming `Relation::*` variants or reaching for concrete `DescriptionService`.
fn classify_engine_relation(relation: Relation, kinds: &[CellKind]) -> Option<EngineRelationKind> {
    if relation == FilesystemFile::relation() && kinds == [CellKind::File] {
        Some(EngineRelationKind::File)
    } else if relation == FilesystemExecutable::relation()
        && kinds == [CellKind::File, CellKind::Flag]
    {
        Some(EngineRelationKind::Executable)
    } else if relation == FilesystemLine::relation()
        && kinds
            == [
                CellKind::File,
                CellKind::Number,
                CellKind::Span,
                CellKind::Symbol,
            ]
    {
        Some(EngineRelationKind::Line)
    } else if relation == FilesystemLineCount::relation()
        && kinds == [CellKind::File, CellKind::Number]
    {
        Some(EngineRelationKind::LineCount)
    } else if relation == FilesystemReadFailure::relation()
        && kinds == [CellKind::File, CellKind::Symbol, CellKind::Span]
    {
        Some(EngineRelationKind::ReadFailure)
    } else {
        None
    }
}

impl CatalogSnapshot {
    /// Captures all static catalog metadata once at owner preparation time from the injected `catalog`.
    #[must_use = "Store CatalogSnapshot in FrozenScanState for worker screening and fills."]
    pub(crate) fn capture<Cat>(catalog: &Cat) -> Self
    where
        Cat: Catalog,
    {
        let all = catalog.all();
        let mut by_relation = FxHashMap::default();
        for &rel in all {
            let number = catalog.number_of(rel);
            let name = catalog.name(rel);
            let cols = catalog.columns(rel);
            let kinds = catalog.kinds(rel);
            let fact_form = catalog.fact_form(rel);
            let scope = catalog.scope_of(rel);
            let tree_reading = catalog.tree_reading(rel);
            let column_names: Box<[NameRef<'static>]> =
                cols.iter().map(|&col| catalog.column_name(col)).collect();
            let shape_cols: Vec<ShapeColumn> = cols
                .iter()
                .map(|&col| ShapeColumn {
                    name: ColumnName::from(<&str>::from(catalog.column_name(col)).to_owned()),
                    kind: catalog.kind(col),
                })
                .collect();
            let (extent_included, extent_excluded) = match fact_form {
                FactForm::NodeTable(extent) => (
                    Some(catalog.effective_extent(extent, Expansions::Included)),
                    Some(catalog.effective_extent(extent, Expansions::Excluded)),
                ),
                FactForm::Filled { .. } => (None, None),
            };
            let engine_kind = classify_engine_relation(rel, kinds);
            let _old = by_relation.insert(
                rel,
                CatalogRelationInfo {
                    number,
                    name,
                    column_names,
                    kinds,
                    fact_form,
                    scope,
                    tree_reading,
                    extent_included,
                    extent_excluded,
                    engine_kind,
                    shape: Shape::from(shape_cols),
                },
            );
        }
        Self { all, by_relation }
    }

    /// Looks up captured static metadata for `relation`.
    #[must_use = "Inspect the captured CatalogRelationInfo for this relation."]
    pub(crate) fn info(&self, relation: Relation) -> Option<&CatalogRelationInfo> {
        self.by_relation.get(&relation)
    }

    /// Returns the captured relation ordinal (`Count`).
    #[must_use = "Use the relation ordinal to index FileFactCache slots."]
    pub(crate) fn number_of(&self, relation: Relation) -> Count {
        self.info(relation)
            .map_or(Count::from(usize::MAX), |entry| entry.number)
    }

    /// Returns the captured relation wire name, if present in the catalog snapshot.
    #[must_use = "Use the relation wire name in diagnostics and lookups."]
    pub(crate) fn name(&self, relation: Relation) -> Option<RelationName> {
        self.info(relation)
            .map(|entry| RelationName::from(<&str>::from(entry.name).to_owned()))
    }

    /// Returns the captured column cell kinds in row order.
    #[must_use = "Inspect the column cell kinds for this relation."]
    pub(crate) fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        self.info(relation).map_or(&[], |entry| entry.kinds)
    }

    /// Returns the captured relation fact form.
    #[must_use = "Inspect the relation fact form for fill and extent logic."]
    pub(crate) fn fact_form(&self, relation: Relation) -> Option<FactForm> {
        self.info(relation).map(|entry| entry.fact_form)
    }

    /// Returns the captured relation scope (`File` or `Project`).
    #[must_use = "Inspect the relation scope to distinguish file vs project relations."]
    pub(crate) fn scope_of(&self, relation: Relation) -> RowScope {
        self.info(relation)
            .map_or(RowScope::File, |entry| entry.scope)
    }

    /// Returns the captured static native tree reading classification.
    #[must_use = "Inspect tree_reading to decide native vs filled reading."]
    pub(crate) fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.info(relation)
            .map_or(TreeReading::Filled, |entry| entry.tree_reading)
    }

    /// Returns the captured effective node extent for `relation` given `expansions`.
    #[must_use = "Use the effective NodeExtent to pick Own vs Whole native reads."]
    pub(crate) fn effective_extent(
        &self,
        relation: Relation,
        expansions: Expansions,
    ) -> NodeExtent {
        match self.info(relation) {
            Some(entry) => match expansions {
                Expansions::Included => entry.extent_included.unwrap_or(NodeExtent::Own),
                Expansions::Excluded => entry.extent_excluded.unwrap_or(NodeExtent::Own),
            },
            None => NodeExtent::Own,
        }
    }

    /// Returns the classified engine filesystem relation kind, if `relation` is engine-synthesized.
    #[must_use = "Inspect the EngineRelationKind to decide whether the engine synthesizes this relation."]
    pub(crate) fn engine_kind(&self, relation: Relation) -> Option<EngineRelationKind> {
        let entry = self.info(relation)?;
        entry.engine_kind
    }

    /// Returns the pre-built table [`Shape`] for `relation`.
    #[must_use = "Pass the catalog Shape to FileBuffers::prepare before filling."]
    pub(crate) fn shape(&self, relation: Relation) -> Option<&Shape> {
        self.info(relation).map(|entry| &entry.shape)
    }
}

impl WordTranslationCache {
    /// Clears only the per-file own-word suffix while retaining the cached frozen base prefix,
    /// shrinking oversized file-local buffers back to soft caps.
    pub(crate) fn clear_file(&mut self) {
        self.own_words.clear();
        if self.own_words.capacity() > crate::scan::constants::SOFT_CAP_OWN_WORD_CACHE {
            self.own_words
                .shrink_to(crate::scan::constants::SOFT_CAP_OWN_WORD_CACHE);
        }
    }

    /// Clears both base and per-file cached translations when the destination run dictionary resets,
    /// shrinking oversized buffers back to soft caps.
    pub(crate) fn clear_all(&mut self) {
        self.base_snapshot = None;
        self.base_words.clear();
        if self.base_words.capacity() > crate::scan::constants::SOFT_CAP_BASE_WORD_CACHE {
            self.base_words
                .shrink_to(crate::scan::constants::SOFT_CAP_BASE_WORD_CACHE);
        }
        self.clear_file();
    }
}

/// Builds the table [`Shape`] of a language-declared [`FileRelation`].
#[must_use = "Pass the named relation Shape to FileBuffers::prepare before filling."]
pub(crate) fn named_shape(schema: &FileRelation) -> Shape {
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
    let diag_base = u64::from(u32::from(DIAGNOSTIC_BASE));
    let absent_span = (u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.start))
        << 32_u32)
        | u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.end));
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

/// Writes an empty engine table together with a catalog [`PartialRead`].
fn empty_with_partial<S>(
    buffers: &mut FileBuffers<S>,
    prepared: &S::Prepared,
    relation: Relation,
    reason: &InputReadFailure,
) -> EngineFillResult<S::Table>
where
    S: Tables,
{
    let writer = ryo_operators::run::service::write(buffers, prepared, RowCount::from(0_usize));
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

/// Catalog for resolving named relations and freezing worker metadata.
#[derive(Debug)]
pub(crate) struct ScanCatalog<Cat, I> {
    /// Source of immutable relation definitions.
    catalog: Cat,
    /// Recorder used when freezing those definitions.
    instruments: I,
}
impl<Cat, I> ScanCatalog<Cat, I>
where
    Cat: Catalog,
    I: instrumentation::Instruments,
{
    /// Bind the catalog and recorder at scan construction.
    pub(crate) const fn new(catalog: Cat, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }

    /// Capture relation metadata once for all workers in a scan.
    pub(crate) fn capture(&self) -> CatalogSnapshot {
        self.instruments
            .measure(crate::scan::types::ScanPoint::ShareCatalog.into(), || {
                CatalogSnapshot::capture(&self.catalog)
            })
    }

    /// Resolve a project relation in the same catalog as the snapshot.
    pub(crate) fn relation_named(
        &self,
        name: NameRef<'_>,
    ) -> ryo_relations::catalog::types::RelationLookup {
        self.catalog.relation_named(name)
    }
}

/// Translate host values using only the selected dictionary operations.
#[derive(Debug)]
pub(crate) struct HostWords<D>(pub(crate) D);
impl<D: ryo_symbols::intern::interface::InternServicePort> HostWords<D> {
    /// Fill the selected host columns with this worker's dictionary numbering.
    pub(crate) fn fill_host<'a>(
        &self,
        columns: Result<
            impl Iterator<Item = impl ExactSizeIterator<Item = super::types::HostValue<'a>>>,
            FileRefusal,
        >,
        words: &mut Dictionary,
        fill: &mut impl ryo_table::table_fill::interface::TableFillServicePort,
    ) -> Result<(), FileRefusal> {
        for column in columns? {
            let mut cells = fill.take();
            cells.clear();
            cells.reserve(column.len());
            for value in column {
                cells.push(match value {
                    super::types::HostValue::Word(word) => word,
                    super::types::HostValue::Text(text) => {
                        CellWord::from(u64::from(u32::from(self.0.intern(words, text))))
                    }
                });
            }
            fill.column(cells);
        }
        Ok(())
    }
}

/// Bind spelling translation for this worker's file relations.
#[derive(Debug)]
pub(crate) struct RelationWords<D, Tab> {
    /// Resolve spellings in a worker dictionary.
    pub(crate) dictionaries: D,
    /// Build the mapping from each file to the worker vocabulary.
    pub(crate) table: Tab,
    /// Translate host cells with the selected dictionary.
    hosts: HostWords<D>,
}
impl<
    D: ryo_symbols::intern::interface::InternServicePort,
    Tab: ryo_table::table::interface::TableServicePort,
> RelationWords<D, Tab>
{
    /// Materializes and packs each unique [`HostSource`] in `referenced` once into sendable
    /// `S::Packed` tables, interning text into `words` so every worker shares exact `TextId`s and
    /// cell buffers without repeating `HostTables::columns`.
    pub(crate) fn fill_shared_host_tables<S, H>(
        &self,
        referenced: &[HostSource],
        suppliers: &[H],
        store: &mut S,
        words: &mut Dictionary,
    ) -> BTreeMap<HostSource, Result<PackedHostTable<S::Packed>, FileRefusal>>
    where
        S: Tables,
        H: HostTables,
    {
        let mut results: BTreeMap<HostSource, Result<PackedHostTable<S::Packed>, FileRefusal>> =
            BTreeMap::new();
        for &source in referenced {
            if results.contains_key(&source) {
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let result = match suppliers.get(supplier_idx) {
                Some(host) => match host.shapes().get(table_idx) {
                    Some(shape) => {
                        let prepared = store.prepare(shape);
                        let mut filler = store.write_filled(&prepared);
                        match self.hosts.fill_host(host.columns(source.table), words, &mut filler) {
                            Ok(()) => match ryo_table::fill_writer::interface::FillWriterServicePort::filled(filler) {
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
                    None => Err(FileRefusal::Operator(
                        ryo_operators::OperatorFault::MissingInput,
                    )),
                },
                None => Err(FileRefusal::Operator(
                    ryo_operators::OperatorFault::MissingInput,
                )),
            };
            let _old = results.insert(source, result);
        }
        results
    }

    /// Fills only the [`HostSource`] tables referenced by this worker job, retaining per-source
    /// refusals for dependent bindings without aborting unrelated bindings.
    #[cfg(test)]
    pub(crate) fn fill_job_host_tables<S, H>(
        &self,
        referenced: &[HostSource],
        suppliers: &[H],
        buffers: &mut FileBuffers<S>,
        words: &mut Dictionary,
    ) -> BTreeMap<HostSource, Result<S::Table, FileRefusal>>
    where
        S: Tables,
        H: HostTables,
    {
        let mut results: BTreeMap<HostSource, Result<S::Table, FileRefusal>> = BTreeMap::new();
        for &source in referenced {
            if results.contains_key(&source) {
                continue;
            }
            let supplier_idx = usize::from(source.supplier);
            let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
            let result = match suppliers.get(supplier_idx) {
                Some(host) => match host.shapes().get(table_idx) {
                    Some(shape) => {
                        let prepared = ryo_operators::run::service::prepare(buffers, shape);
                        let mut filler =
                            ryo_operators::run::service::write_filled(buffers, &prepared);
                        match self
                            .hosts
                            .fill_host(host.columns(source.table), words, &mut filler)
                        {
                            Ok(()) => match ryo_operators::run::service::filled(buffers, filler) {
                                Ok(validated) => {
                                    Ok(ryo_operators::run::service::bound(buffers, &validated))
                                }
                                Err(table_err) => Err(FileRefusal::Table(table_err)),
                            },
                            Err(refusal) => Err(refusal),
                        }
                    }
                    None => Err(FileRefusal::Operator(
                        ryo_operators::OperatorFault::MissingInput,
                    )),
                },
                None => Err(FileRefusal::Operator(
                    ryo_operators::OperatorFault::MissingInput,
                )),
            };
            let _old = results.insert(source, result);
        }
        results
    }
    /// Install the selected dictionary operations once.
    pub(crate) fn new(dictionaries: D, table: Tab) -> Self {
        Self {
            hosts: HostWords(dictionaries.clone()),
            dictionaries,
            table,
        }
    }
    /// Synchronizes cached translations with `file_dict` and builds an immutable [`WordMap`]
    /// snapshot for one validated fill slot.
    pub(crate) fn snapshot(
        &self,
        cache: &mut WordTranslationCache,
        file_dict: &Dictionary,
        run_dict: &mut Dictionary,
        reserved: &ReservedWords,
    ) -> WordMap {
        let base = file_dict.as_ref();
        let base_len = u64::from(ryo_symbols::lookup::types::TextCount::from(base));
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
        let end = u64::from(ryo_symbols::lookup::types::TextCount::from(file_dict));
        let next_start = base_len.saturating_add(u64::try_from(cache.own_words.len()).unwrap_or(0));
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
    }
    /// Translates one `Symbol` cell word from `copy.src_dict` into `dst_dict`, remapping the absent sentinel.
    fn translate_symbol_cell<S>(
        &self,
        copy: &GroupTableCopy<'_, S>,
        cell: CellWord,
        dst_dict: &mut Dictionary,
    ) -> CellWord
    where
        S: Tables,
    {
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
    /// Copies an already-filled table into another group's buffers, translating `Symbol` cells
    /// from the source group's dictionary into the destination group's dictionary without re-filling.
    #[must_use = "Store the translated table in the destination group's cache or named table map."]
    pub(crate) fn copy_table_across_groups<S>(
        &self,
        copy: &GroupTableCopy<'_, S>,
        dst_buffers: &mut FileBuffers<S>,
        dst_dict: &mut Dictionary,
    ) -> S::Table
    where
        S: Tables,
    {
        let reader = copy.reader_store.read(copy.src_table);
        let row_count = usize::from(reader.rows());
        let columns = Shape::as_ref(copy.shape);
        let prepared = ryo_operators::run::service::prepare(dst_buffers, copy.shape);
        let mut writer =
            ryo_operators::run::service::write(dst_buffers, &prepared, RowCount::from(row_count));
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
                    self.translate_symbol_cell(copy, cell, dst_dict)
                } else {
                    cell
                };
                row_cells.push(translated);
            }
            writer.row(&row_cells);
        }
        writer.finish()
    }
    /// Validates a validated catalog relation fill, binding symbol words on the first nonempty `Symbol`
    /// column and preserving interning before any subsequent extent fault.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Provider`] when any `Node`, `Span`, or `File` column violates `bounds`.
    pub(crate) fn validate_and_bind_catalog_fill<S>(
        &self,
        catalog: &CatalogSnapshot,
        meta: &CatalogFillMeta<'_>,
        slot: &S::Validated,
        words: &mut FillWordState<'_>,
        buffers: &mut FileBuffers<S>,
    ) -> Result<S::Table, FileRefusal>
    where
        S: Tables,
    {
        let Some(info) = catalog.info(meta.relation) else {
            return Ok(ryo_operators::run::service::bound(buffers, slot));
        };
        let mut words_bound = false;
        for (idx, (&kind, &col_name)) in info.kinds.iter().zip(info.column_names.iter()).enumerate()
        {
            let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let (is_nonempty, fault) = {
                let raw_reader = ryo_operators::run::service::raw(buffers, slot);
                let nonempty = usize::from(raw_reader.rows()) > 0_usize;
                let fault = check_column_extent(kind, col_name, &raw_reader, col_num, meta.bounds);
                (nonempty, fault)
            };
            if kind == CellKind::Symbol && is_nonempty && !words_bound {
                let map = self.snapshot(
                    words.word_cache,
                    words.file_dict,
                    words.run_dict,
                    meta.reserved,
                );
                ryo_operators::run::service::bind_words(buffers, slot, || map);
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
        Ok(ryo_operators::run::service::bound(buffers, slot))
    }
    /// Populates the on-demand `filesystem.line` table for `bytes`, stripping LF and CRLF endings.
    fn fill_lines_table<S>(
        &self,
        file_word: CellWord,
        bytes: FileBytes<'_>,
        prepared: &S::Prepared,
        buffers: &mut FileBuffers<S>,
        run_words: &mut Dictionary,
    ) -> S::Table
    where
        S: Tables,
    {
        let raw: &[u8] = bytes.into();
        let line_count = usize::from(count_lines(bytes));
        let mut writer =
            ryo_operators::run::service::write(buffers, prepared, RowCount::from(line_count));
        let mut push_line = |line_num: Count, start: Count, end: Count| {
            let start_idx = usize::from(start);
            let end_idx = usize::from(end);
            let line_slice = raw.get(start_idx..end_idx).unwrap_or(&[]);
            let sym = if core::str::from_utf8(line_slice).is_ok() {
                self.dictionaries
                    .intern(run_words, TextBytes::from(line_slice))
            } else {
                let normalized = String::from_utf8_lossy(line_slice);
                self.dictionaries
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
    /// Synthesizes one built-in engine filesystem relation for the visited file.
    pub(crate) fn fill_engine_relation<S>(
        &self,
        catalog: &CatalogSnapshot,
        req: EngineFillRequest<'_>,
        buffers: &mut FileBuffers<S>,
        run_words: &mut Dictionary,
    ) -> EngineFillResult<S::Table>
    where
        S: Tables,
    {
        let empty_shape = Shape::from(Vec::new());
        let shape = catalog.shape(req.relation).unwrap_or(&empty_shape);
        let prepared = ryo_operators::run::service::prepare(buffers, shape);
        let file_word = CellWord::from(u64::from(u32::from(req.file_id)));
        match req.kind {
            EngineRelationKind::File => match req.read {
                FileRead::Available { .. } | FileRead::Unreadable(_) => {
                    let mut writer = ryo_operators::run::service::write(
                        buffers,
                        &prepared,
                        RowCount::from(1_usize),
                    );
                    writer.row(&[file_word]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                FileRead::Missing(reason) => {
                    empty_with_partial(buffers, &prepared, req.relation, reason)
                }
            },
            EngineRelationKind::Executable => match req.executable {
                Ok(perm) => {
                    let flag = u64::from(perm == ExecutablePermission::Executable);
                    let mut writer = ryo_operators::run::service::write(
                        buffers,
                        &prepared,
                        RowCount::from(1_usize),
                    );
                    writer.row(&[file_word, CellWord::from(flag)]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                Err(failure) => empty_with_partial(buffers, &prepared, req.relation, failure),
            },
            EngineRelationKind::Line => match req.read {
                FileRead::Available { bytes, .. } => EngineFillResult {
                    table: self.fill_lines_table(file_word, bytes, &prepared, buffers, run_words),
                    partial: None,
                },
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    empty_with_partial(buffers, &prepared, req.relation, reason)
                }
            },
            EngineRelationKind::LineCount => match req.read {
                FileRead::Available { bytes, .. } => {
                    let lines = u64::try_from(usize::from(count_lines(bytes))).unwrap_or(u64::MAX);
                    let mut writer = ryo_operators::run::service::write(
                        buffers,
                        &prepared,
                        RowCount::from(1_usize),
                    );
                    writer.row(&[file_word, CellWord::from(lines)]);
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    empty_with_partial(buffers, &prepared, req.relation, reason)
                }
            },
            EngineRelationKind::ReadFailure => match req.read {
                FileRead::Available { .. } => {
                    let writer = ryo_operators::run::service::write(
                        buffers,
                        &prepared,
                        RowCount::from(0_usize),
                    );
                    EngineFillResult {
                        table: writer.finish(),
                        partial: None,
                    }
                }
                FileRead::Missing(reason) | FileRead::Unreadable(reason) => {
                    let sym = self
                        .dictionaries
                        .intern(run_words, TextBytes::from(reason.as_ref().as_bytes()));
                    let mut writer = ryo_operators::run::service::write(
                        buffers,
                        &prepared,
                        RowCount::from(1_usize),
                    );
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
    /// Validates one named relation filler against `ctx.bounds`, binding words on its first symbol column.
    fn finish_named_schema<S>(
        &self,
        schema: &FileRelation,
        rel_name: RelationName,
        filler: S::Filler,
        ctx: &NamedReadContext<'_>,
        state: &mut NamedReadBuffers<'_, S>,
    ) -> Result<S::Table, FileRefusal>
    where
        S: Tables,
    {
        let buffers = &mut *state.buffers;
        let validated =
            ryo_operators::run::service::filled(buffers, filler).map_err(|table_err| {
                FileRefusal::Fill {
                    relation: rel_name.clone(),
                    error: table_err,
                }
            })?;
        let mut words_bound = false;
        for (idx, col) in schema.columns.iter().enumerate() {
            let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let (nonempty, fault) = {
                let raw_reader = ryo_operators::run::service::raw(buffers, &validated);
                let nonempty = usize::from(raw_reader.rows()) > 0_usize;
                let fault =
                    check_column_extent(col.kind, col.name, &raw_reader, col_num, ctx.bounds);
                (nonempty, fault)
            };
            if col.kind == CellKind::Symbol && nonempty && !words_bound {
                let map = self.snapshot(
                    state.named_cache,
                    state.named_words,
                    state.run_words,
                    state.reserved,
                );
                ryo_operators::run::service::bind_words(buffers, &validated, || map);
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
        Ok(ryo_operators::run::service::bound(buffers, &validated))
    }
    /// Reads all surviving language-declared named relations once in name order, retaining separate
    /// results, errors, and partials per schema.
    pub(crate) fn read_named_tables<S, F>(
        &self,
        facts: &mut F,
        ctx: &NamedReadContext<'_>,
        state: &mut NamedReadBuffers<'_, S>,
    ) -> NamedReadResult<S::Table>
    where
        S: Tables,
        F: FactAccess,
    {
        let mut out = NamedReadResult::default();
        if ctx.schemas.is_empty() {
            return out;
        }
        let mut fillers = Vec::with_capacity(ctx.schemas.len());
        for schema in ctx.schemas {
            let shape = named_shape(schema);
            let prepared = ryo_operators::run::service::prepare(state.buffers, &shape);
            fillers.push(ryo_operators::run::service::write_filled(
                state.buffers,
                &prepared,
            ));
        }
        let request = NamedRequest {
            relations: ctx.schemas,
            words: state.named_words,
        };
        let answers = facts.named(request, &mut fillers);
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
