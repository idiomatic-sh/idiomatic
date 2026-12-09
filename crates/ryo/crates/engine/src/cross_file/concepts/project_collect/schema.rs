//! Symbol decoding, observation batching, packed slice writing, and collector draining helpers.

use super::types::ProjectRowCollector;
use crate::cross_file::concepts::population::types::{CollectedPartial, PopulationCatalog};
use crate::cross_file::constants::{
    MSG_UNBOUND_PARTIAL_FILE, MSG_UNBOUND_PROJECT_FILE_PREFIX, MSG_UNREQUESTED_RELATION_PREFIX,
    NULL_WORD,
};
use crate::cross_file::types::{PartialPlace, ProjectAuthority, ProjectInputs};
use crate::scan::concepts::file_relations::schema::catalog_shape;
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use rustc_hash::FxHashMap;
use ryo_language::{
    ByteSlice, EntryObservation, FilePath, FileProject, ObservedEntries, ProjectEntries,
    Repository, SymbolTable as _, SymbolTableService, SymbolText, Symbols,
};
use ryo_relations::{Catalog, FileId, NO_FILE, NO_SYMBOL, Relation, Symbol};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackedColumn, RowCount, RowNumber, StoredRead,
    TableError, TableFill, TableWrite as _, Tables,
};

/// Decodes one language `Symbol` from `symbols` into the destination `Dictionary`.
pub(crate) fn intern_language_symbol(
    symbols: &Symbols,
    raw_word: CellWord,
    words: &mut Dictionary,
) -> CellWord {
    let raw = u64::from(raw_word);
    if raw == NULL_WORD {
        return CellWord::from(NULL_WORD);
    }
    let Ok(sym_u32) = u32::try_from(raw) else {
        return CellWord::from(NULL_WORD);
    };
    let sym = Symbol::from(sym_u32);
    if sym == NO_SYMBOL {
        return CellWord::from(NULL_WORD);
    }
    match SymbolTableService.text_of(symbols, ByteSlice::default(), sym) {
        SymbolText::Text(name) => {
            let text_str: &str = name.into();
            let id = words.intern(TextBytes::from(text_str.as_bytes()));
            CellWord::from(u64::from(u32::from(id)))
        }
        SymbolText::NoBytes | SymbolText::NotUtf8 => CellWord::from(NULL_WORD),
    }
}

/// Observes a sorted, deduplicated candidate path batch in a single `observe.entries` call.
pub(crate) fn observe_sorted_entries(
    observe: &dyn FileProject,
    entries: &mut ProjectEntries,
) -> ObservedEntries {
    entries.0.sort_unstable();
    entries.0.dedup();
    if entries.0.is_empty() {
        return ObservedEntries::default();
    }
    observe.entries(&entries.0)
}

/// Outcome of comparing an observation receipt against the observed entry batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReceiptCheck {
    /// Receipt matches observed entries in exact order.
    Matches,
    /// Receipt differs from the observed entry batch.
    Mismatched,
}

/// Open store writer paired with its catalog column kinds.
pub(crate) struct RelationWriter<W> {
    /// Column cell kinds in declared catalog order.
    pub kinds: &'static [CellKind],
    /// Active table writer receiving staged rows.
    pub writer: W,
}

/// Checks whether a provider's observation receipt matches the observed input batch in order.
#[must_use = "Refuse the project read when the observation receipt differs from its input."]
pub(crate) fn receipt_matches(
    observed: &ObservedEntries,
    receipt: &[EntryObservation],
) -> ReceiptCheck {
    if observed.as_slice() == receipt {
        ReceiptCheck::Matches
    } else {
        ReceiptCheck::Mismatched
    }
}

/// Converts [`ProjectAuthority`] into [`Repository`].
#[must_use = "Pass the repository kind to ProjectRequest or ProjectToRead."]
pub(crate) const fn repository_kind(inputs: &ProjectInputs<'_>) -> Repository {
    match inputs.authority {
        ProjectAuthority::Given => Repository::Given,
        ProjectAuthority::Disk(_) => Repository::Disk,
    }
}

/// Writes one precollected packed block into a `TableFill` sink, replacing `File` cells with
/// `target_file` and interning `Symbol` cells into `words`.
pub(crate) fn write_packed_slice<K, W>(
    packed: Option<&K>,
    kinds: &[CellKind],
    source_words: &FrozenDictionary,
    target_file: FileId,
    words: &mut Dictionary,
    sink: &mut W,
) -> Count
where
    K: StoredRead,
    W: TableFill,
{
    let row_count = packed.map_or(0_usize, |block| usize::from(block.rows()));
    let file_word = CellWord::from(u64::from(u32::from(target_file)));
    let null_cell = CellWord::from(NULL_WORD);
    for (col_idx, &kind) in kinds.iter().enumerate() {
        let mut column_cells = sink.take();
        column_cells.clear();
        column_cells.reserve(row_count);
        if let Some(block) = packed {
            let col_num = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            for row_idx in 0_usize..row_count {
                let row_num = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                let raw = block.cell(row_num, col_num);
                let out_cell = match kind {
                    CellKind::File if u64::from(raw) == NULL_WORD => null_cell,
                    CellKind::File => file_word,
                    CellKind::Symbol => {
                        if u64::from(raw) == NULL_WORD {
                            null_cell
                        } else if let Ok(id) = u32::try_from(u64::from(raw)) {
                            let bytes = source_words.text(TextId::from(id));
                            let mapped = words.intern(bytes);
                            CellWord::from(u64::from(u32::from(mapped)))
                        } else {
                            null_cell
                        }
                    }
                    CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => raw,
                };
                column_cells.push(out_cell);
            }
        }
        sink.column(column_cells);
    }
    Count::from(row_count)
}

/// Materializes staged rows from `collector` into store writers and validates file bounds.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] on unrequested relations or unbound file references.
pub(crate) fn drain_into_writers<S, Cat>(
    catalog: &Cat,
    collector: ProjectRowCollector,
    symbols: &Symbols,
    paths: &[FilePath],
    words: &mut Dictionary,
    writers: &mut FxHashMap<Relation, RelationWriter<S::Writer>>,
    partials_out: &mut Vec<CollectedPartial>,
) -> Result<(), FileRefusal>
where
    S: Tables,
    Cat: Catalog,
{
    let no_file_raw = u64::from(u32::from(NO_FILE));
    for staged in collector.rows {
        let Some(entry) = writers.get_mut(&staged.relation) else {
            let name: &str = catalog.name(staged.relation).into();
            return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
            ))));
        };
        let mut cells = Vec::with_capacity(entry.kinds.len());
        for (&kind, &raw_word) in entry.kinds.iter().zip(staged.words.iter()) {
            let raw = raw_word.0;
            let translated = match kind {
                CellKind::Symbol => intern_language_symbol(symbols, CellWord::from(raw), words),
                CellKind::File if raw == no_file_raw || raw == NULL_WORD => {
                    CellWord::from(NULL_WORD)
                }
                CellKind::File => {
                    let idx = usize::try_from(raw).unwrap_or(usize::MAX);
                    if idx >= paths.len() {
                        let name: &str = catalog.name(staged.relation).into();
                        return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                            "{MSG_UNBOUND_PROJECT_FILE_PREFIX}{name}"
                        ))));
                    }
                    CellWord::from(raw)
                }
                CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => {
                    CellWord::from(raw)
                }
            };
            cells.push(translated);
        }
        entry.writer.row(&cells);
    }
    for partial in collector.partials {
        let place = match partial.file {
            None => PartialPlace::Repository,
            Some(file_id) => {
                let idx = usize::try_from(u32::from(file_id)).unwrap_or(usize::MAX);
                let Some(path) = paths.get(idx) else {
                    return Err(FileRefusal::Project(ProjectRefusal::from(
                        MSG_UNBOUND_PARTIAL_FILE.to_owned(),
                    )));
                };
                PartialPlace::File(path.clone())
            }
        };
        partials_out.push(CollectedPartial {
            relation: partial.relation,
            at: place,
            cause: partial.cause,
            lacking: partial.missing,
        });
    }
    Ok(())
}

/// Drains a validated `ProjectFileRows` collector into the `visit_indices` slots of `fills`.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] when the provider emitted an unrequested relation.
#[expect(
    clippy::too_many_arguments,
    reason = "In-visit draining maps staged file rows and partials onto selected TableFill slots."
)]
pub(crate) fn drain_visit_rows<W>(
    catalog: &PopulationCatalog,
    collector: ProjectRowCollector,
    symbols: &Symbols,
    inventory_at: FileId,
    target_file: FileId,
    visit_rels: &[Relation],
    visit_indices: &[Count],
    words: &mut Dictionary,
    fills: &mut [W],
    partials_out: &mut Vec<PartialRead>,
) -> Result<Count, FileRefusal>
where
    W: TableFill,
{
    let at_u64 = u64::from(u32::from(inventory_at));
    let no_file_raw = u64::from(u32::from(NO_FILE));
    let target_raw = u64::from(u32::from(target_file));
    let mut staged_cols: Vec<Vec<Vec<u64>>> = visit_rels
        .iter()
        .map(|&rel| vec![Vec::new(); catalog.kinds(rel).len()])
        .collect();
    let mut written_rows = 0_usize;

    'rows: for row in collector.rows {
        let Some(pos) = visit_rels.iter().position(|&rel| rel == row.relation) else {
            let name: &str = catalog.name(row.relation).into();
            return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
            ))));
        };
        let kinds = catalog.kinds(row.relation);
        let mut kept = Vec::with_capacity(kinds.len());
        for (&kind, &raw_word) in kinds.iter().zip(row.words.iter()) {
            let raw = raw_word.0;
            let val = match kind {
                CellKind::Symbol => {
                    u64::from(intern_language_symbol(symbols, CellWord::from(raw), words))
                }
                CellKind::File if raw == no_file_raw || raw == NULL_WORD => NULL_WORD,
                CellKind::File if raw != at_u64 => continue 'rows,
                CellKind::File => target_raw,
                CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => raw,
            };
            kept.push(val);
        }
        if let Some(cols_for_rel) = staged_cols.get_mut(pos) {
            for (col_buf, val) in cols_for_rel.iter_mut().zip(kept) {
                col_buf.push(val);
            }
        }
        written_rows = written_rows.saturating_add(1_usize);
    }

    for (cols, &fill_idx) in staged_cols.into_iter().zip(visit_indices) {
        if let Some(sink) = fills.get_mut(usize::from(fill_idx)) {
            for raw_col in cols {
                let mut buf = sink.take();
                buf.clear();
                buf.reserve(raw_col.len());
                for val in raw_col {
                    buf.push(CellWord::from(val));
                }
                sink.column(buf);
            }
        }
    }

    for partial in collector.partials {
        match partial.file {
            None => partials_out.push(PartialRead::catalog(
                partial.relation,
                partial.cause,
                partial.missing,
            )),
            Some(file_id) if file_id == inventory_at => partials_out.push(PartialRead::catalog(
                partial.relation,
                partial.cause,
                partial.missing,
            )),
            Some(_) => {}
        }
    }
    Ok(Count::from(written_rows))
}

/// Packs one store table with all original columns preserved.
///
/// # Errors
///
/// Propagates [`TableError`] if packing fails.
pub(crate) fn pack_whole_table<S>(
    store: &mut S,
    table: &S::Table,
    width: Count,
) -> Result<S::Packed, TableError>
where
    S: Tables,
{
    let count = usize::from(width);
    let mut cols = Vec::with_capacity(count);
    cols.resize_with(count, || PackedColumn::Original);
    store.pack(table, CellWord::from(0_u64), cols)
}

/// Writes an empty table of `kinds.len()` columns into a `TableFill` sink.
pub(crate) fn write_empty_fill<W>(kinds: &[CellKind], sink: &mut W)
where
    W: TableFill,
{
    for _ in kinds {
        let mut buf = sink.take();
        buf.clear();
        sink.column(buf);
    }
}

/// Opens an empty writer for `relation` in `store` using `catalog` metadata.
pub(crate) fn open_relation_writer<S, Cat>(
    store: &mut S,
    catalog: &Cat,
    relation: Relation,
) -> RelationWriter<S::Writer>
where
    S: Tables,
    Cat: Catalog,
{
    let shape = catalog_shape(catalog, relation);
    let prepared = store.prepare(&shape);
    let writer = store.write(&prepared, RowCount::from(0_usize));
    RelationWriter {
        kinds: catalog.kinds(relation),
        writer,
    }
}

/// Finishes and releases every open writer in `relations` order so store pools are reclaimed on refusal.
pub(crate) fn release_writers<S>(
    store: &mut S,
    writers: &mut FxHashMap<Relation, RelationWriter<S::Writer>>,
    relations: &[Relation],
) where
    S: Tables,
{
    for &rel in relations {
        if let Some(entry) = writers.remove(&rel) {
            let table = entry.writer.finish();
            store.release(table);
        }
    }
}
