//! Closed project population key construction, caching, provider collection, row staging,
//! symbol decoding, observation batching, and packed slice writing.
use super::interface::ProjectCollectServicePort;
use super::types::{
    ClosedCollectRequest, DigestState, DigestTag, InventoryInputs, ObservationFreshness,
    ProjectRowCollector, RawWord, ReceiptCheck, RelationWriter, RowWidth, StagedPartial,
    StagedRowSpan, ValidatedProject,
};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::population::types::{
    ClosedPopulationKey, CollectedPartial, CollectedPopulation, InventoryInputsDigest,
    OwnedAuthority, VisitDrainTarget,
};
use crate::cross_file::constants::{
    MSG_RECEIPT_DIFFERS, MSG_UNBOUND_PARTIAL_FILE, MSG_UNBOUND_PROJECT_FILE_PREFIX,
    MSG_UNREQUESTED_RELATION_PREFIX, NULL_WORD,
};
use crate::cross_file::types::ClosedPopulations;
use crate::cross_file::types::{
    CrossFileCount, CrossFilePoint, PartialPlace, ProjectAuthority, ProjectInputs, ProjectRoot,
    RequestFile,
};
use crate::missing::interface::MissingServicePort;
use crate::scan::types::PartialRead;

use crate::scan::errors::{FileRefusal, PartialCause, ProjectRefusal};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::Repository;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::FileNote;
use ryo_language::connection::concepts::language_port::types::ProjectAnswer;
use ryo_language::connection::concepts::language_port::types::ProjectToRead;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::interface::RelationsItem as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportScope, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, PackedColumn, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::sync::Arc;

impl DigestState {
    /// Starts a new deterministic 128-bit digest state.
    pub(crate) const fn new() -> Self {
        Self([0xCBF2_9CE4_8422_2325_u64, 0x8422_2325_CBF2_9CE4_u64])
    }

    /// Mixes one domain-tagged byte slice with length-prefixing into the digest state.
    fn mix(&mut self, tag: DigestTag, bytes: ByteSlice<'_>) {
        const P0: u64 = 0x9E37_79B9_7F4A_7C15_u64;
        const P1: u64 = 0xBF58_476D_1CE4_E5B9_u64;
        let tag_u64 = match tag {
            DigestTag::InventoryPath => 1_u64,
            DigestTag::Read => 2_u64,
            DigestTag::NoteLanguage => 3_u64,
            DigestTag::NoteBytes => 4_u64,
            DigestTag::NoteAbsent => 5_u64,
            DigestTag::ManifestText => 6_u64,
            DigestTag::ManifestAbsent => 7_u64,
            DigestTag::UnreadPath => 8_u64,
            DigestTag::UnreadReason => 9_u64,
            DigestTag::AbsentPath => 10_u64,
            DigestTag::MissingSlot => 11_u64,
        };
        let raw: &[u8] = bytes.into();
        let len = u64::try_from(raw.len()).unwrap_or(u64::MAX);
        self.0[0] = (self.0[0] ^ tag_u64).wrapping_mul(P0) ^ len;
        self.0[1] = self.0[1].rotate_left(13_u32).wrapping_add(tag_u64) ^ len.wrapping_mul(P1);
        let (chunks, remainder) = raw.as_chunks::<8_usize>();
        for chunk in chunks {
            let word = u64::from_le_bytes(*chunk);
            self.0[0] = (self.0[0].rotate_left(13_u32) ^ word).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(17_u32) ^ word).wrapping_mul(P1);
        }
        for &byte in remainder {
            self.0[0] = (self.0[0] ^ u64::from(byte)).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(7_u32) ^ u64::from(byte)).wrapping_mul(P1);
        }
    }

    /// Computes a deterministic 128-bit digest over inventory read state, notes, and manifests.
    pub(crate) fn digest_inventory<S>(
        inputs: &ProjectInputs<'_>,
        inventory_files: &[RequestFile<'_>],
        joined: &JoinedHandovers<S>,
    ) -> InventoryInputsDigest
    where
        S: Tables,
    {
        let mut state = Self::new();
        for (idx, inv_path) in inputs.inventory.iter().enumerate() {
            state.mix(
                DigestTag::InventoryPath,
                ByteSlice::from(inv_path.as_ref().as_bytes()),
            );
            match inventory_files.get(idx) {
                Some(RequestFile::Read { file, .. } | RequestFile::OnDisk { file, .. }) => {
                    state.mix(DigestTag::Read, ByteSlice::default());
                    if let Some(entry) = joined.notes.get(file) {
                        let lang_bytes = u32::from(entry.language).to_le_bytes();
                        state.mix(DigestTag::NoteLanguage, ByteSlice::from(&lang_bytes[..]));
                        state.mix(DigestTag::NoteBytes, ByteSlice::from(&entry.bytes));
                    } else {
                        state.mix(DigestTag::NoteAbsent, ByteSlice::default());
                    }
                    if let Some(text) = joined.manifests.get(file) {
                        state.mix(
                            DigestTag::ManifestText,
                            ByteSlice::from(text.as_ref().as_bytes()),
                        );
                    } else {
                        state.mix(DigestTag::ManifestAbsent, ByteSlice::default());
                    }
                }
                Some(RequestFile::Unread { refused, .. }) => {
                    state.mix(
                        DigestTag::UnreadPath,
                        ByteSlice::from(refused.path.as_ref().as_bytes()),
                    );
                    state.mix(
                        DigestTag::UnreadReason,
                        ByteSlice::from(refused.reason.as_ref().as_bytes()),
                    );
                }
                Some(RequestFile::Absent { path, .. }) => {
                    state.mix(
                        DigestTag::AbsentPath,
                        ByteSlice::from(path.as_ref().as_bytes()),
                    );
                }
                None => {
                    state.mix(DigestTag::MissingSlot, ByteSlice::default());
                }
            }
        }
        InventoryInputsDigest(state.0)
    }
}

impl From<ProjectFileRows> for ProjectRowCollector {
    fn from(mut rows: ProjectFileRows) -> Self {
        let mut collector = Self::default();
        let _delivery = Delivery::from((&mut rows, &mut collector));
        collector
    }
}

impl ProjectRowCollector {
    #[inline]
    fn words(&mut self, relation: Relation, words: &[CellWord]) {
        self.words
            .extend(words.iter().map(|&word| RawWord(u64::from(word))));
        self.rows.push(StagedRowSpan {
            relation,
            width: RowWidth(words.len()),
        });
    }

    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        self.partials.push(StagedPartial {
            relation,
            file: match scope {
                ReportScope::Project => None,
                ReportScope::File(file) => Some(file),
            },
            cause: PartialCause::from(<&str>::from(report).to_owned()),
            missing,
        });
    }
}

/// Expands `Rows<Row>` for every catalog relation using `RelationsItem`.
macro_rules! impl_collector_rows {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::catalog::schema::$row> for ProjectRowCollector {
                fn write(&mut self, row: ::ryo_relations::catalog::schema::$row) {
                    let words = ::ryo_relations::catalog::schema::$item::words(row);
                    self.words(Relation::$item, words.as_ref());
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.report(Relation::$item, ReportScope::Project, report, missing);
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.report(Relation::$item, ReportScope::File(file), report, missing);
                }
            }
        )* )*
    };
}

ryo_relations::each_relation!(impl_collector_rows);

/// Sub-service owning the injected symbol table for decoding language symbols into store
/// dictionaries during project population collection and in-visit row draining.
#[derive(Debug)]
pub(crate) struct SymbolInterner<Sym, D> {
    /// Shared language symbol table reader.
    symbols: Arc<Sym>,
    /// Resolve project spelling IDs.
    dictionaries: D,
}

impl<Sym, D: InternServicePort> SymbolInterner<Sym, D>
where
    Sym: SymbolTable,
{
    /// Writes one precollected packed block into a `TableFill` sink, replacing `File` cells with
    /// `target_file` and interning `Symbol` cells into `words`.
    pub(crate) fn write_packed_slice<K, W>(
        &self,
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
                                let bytes = TextBytes::from(&source_words[TextId::from(id)]);
                                let mapped = self.dictionaries.intern(words, bytes);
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

    /// Constructs a symbol interner owning `symbols`.
    pub(crate) const fn new(symbols: Arc<Sym>, dictionaries: D) -> Self {
        Self {
            symbols,
            dictionaries,
        }
    }

    /// Decodes one language `Symbol` from `symbols` into the destination `Dictionary`.
    fn intern_language_symbol(
        &self,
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
        if sym == Symbol::NO_SYMBOL {
            return CellWord::from(NULL_WORD);
        }
        match self.symbols.text_of(symbols, ByteSlice::default(), sym) {
            SymbolText::Text(name) => {
                let text_str: &str = name.into();
                let id = self
                    .dictionaries
                    .intern(words, TextBytes::from(text_str.as_bytes()));
                CellWord::from(u64::from(u32::from(id)))
            }
            SymbolText::NoBytes | SymbolText::NotUtf8 => CellWord::from(NULL_WORD),
        }
    }

    /// Drains a validated `ProjectFileRows` collector into the `target.visit_indices` slots of `fills`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] when the provider emitted an unrequested relation.
    pub(crate) fn drain_visit_rows<W>(
        &self,
        collector: ProjectRowCollector,
        target: &VisitDrainTarget<'_>,
        words: &mut Dictionary,
        fills: &mut [W],
        partials_out: &mut Vec<PartialRead>,
    ) -> Result<Count, FileRefusal>
    where
        W: TableFill,
    {
        let at_u64 = u64::from(u32::from(target.inventory_at));
        let no_file_raw = u64::from(u32::from(FileId::NO_FILE));
        let target_raw = u64::from(u32::from(target.target_file));
        let mut staged_cols: Vec<Vec<Vec<u64>>> = target
            .visit_rels
            .iter()
            .map(|&rel| vec![Vec::new(); target.catalog.kinds(rel).len()])
            .collect();
        let mut written_rows = 0_usize;
        let mut word_offset = 0_usize;
        let mut kept = Vec::new();

        'rows: for row in collector.rows {
            let width = row.width.0;
            let row_end = word_offset.saturating_add(width);
            let row_words = collector.words.get(word_offset..row_end).unwrap_or(&[]);
            word_offset = row_end;
            let Some(pos) = target
                .visit_rels
                .iter()
                .position(|&rel| rel == row.relation)
            else {
                let name: &str = target.catalog.name(row.relation).into();
                return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                    "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
                ))));
            };
            let kinds = target.catalog.kinds(row.relation);
            kept.clear();
            for (&kind, &raw_word) in kinds.iter().zip(row_words.iter()) {
                let raw = raw_word.0;
                let val = match kind {
                    CellKind::Symbol => u64::from(self.intern_language_symbol(
                        target.symbols,
                        CellWord::from(raw),
                        words,
                    )),
                    CellKind::File if raw == no_file_raw || raw == NULL_WORD => NULL_WORD,
                    CellKind::File if raw != at_u64 => continue 'rows,
                    CellKind::File => target_raw,
                    CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => raw,
                };
                kept.push(val);
            }
            if let Some(cols_for_rel) = staged_cols.get_mut(pos) {
                for (col_buf, &val) in cols_for_rel.iter_mut().zip(kept.iter()) {
                    col_buf.push(val);
                }
            }
            written_rows = written_rows.saturating_add(1_usize);
        }

        for (cols, &fill_idx) in staged_cols.into_iter().zip(target.visit_indices) {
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
                Some(file_id) if file_id == target.inventory_at => {
                    partials_out.push(PartialRead::catalog(
                        partial.relation,
                        partial.cause,
                        partial.missing,
                    ));
                }
                Some(_) => {}
            }
        }
        Ok(Count::from(written_rows))
    }
}

/// Observes a sorted, deduplicated candidate path batch in a single `observe.entries` call.
pub(crate) fn observe_sorted_entries<P>(
    observe: &P,
    entries: &mut ProjectEntries,
) -> ObservedEntries
where
    P: FileProject + ?Sized,
{
    entries.0.sort_unstable();
    entries.0.dedup();
    if entries.0.is_empty() {
        return ObservedEntries::default();
    }
    observe.entries(&entries.0)
}

/// Checks whether a provider's observation receipt matches the observed input batch in order.
#[must_use = "Refuse the project read when the observation receipt differs from its input."]
pub(crate) fn receipt_matches(
    observed: &ObservedEntries,
    receipt: &[EntryObservation],
) -> ReceiptCheck {
    if observed.as_ref() == receipt {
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

/// Sub-service owning the injected catalog and symbol table for opening and draining project
/// relation writers.
#[derive(Debug)]
pub(crate) struct ProjectWriterService<Cat, Sym, D> {
    /// Shared relation catalog metadata.
    catalog: Arc<Cat>,
    /// Shared language symbol interner.
    interner: SymbolInterner<Sym, D>,
}

impl<Cat, Sym, D: InternServicePort> ProjectWriterService<Cat, Sym, D>
where
    Cat: Catalog,
    Sym: SymbolTable,
{
    /// Constructs a project writer service owning `catalog` and `symbols`.
    pub(crate) const fn new(catalog: Arc<Cat>, symbols: Arc<Sym>, dictionaries: D) -> Self {
        Self {
            catalog,
            interner: SymbolInterner::new(symbols, dictionaries),
        }
    }

    /// Builds the table [`Shape`] of a catalog relation from the injected catalog.
    fn catalog_shape(&self, relation: Relation) -> Shape {
        let columns = self
            .catalog
            .columns(relation)
            .iter()
            .map(|&col| ShapeColumn {
                name: ColumnName::from(<&str>::from(self.catalog.column_name(col)).to_owned()),
                kind: self.catalog.kind(col),
            })
            .collect::<Vec<_>>();
        Shape::from(columns)
    }

    /// Opens an empty writer for `relation` in `store` using the injected catalog metadata.
    pub(crate) fn open_relation_writer<S>(
        &self,
        store: &mut S,
        relation: Relation,
    ) -> RelationWriter<S::Writer>
    where
        S: Tables,
    {
        let shape = self.catalog_shape(relation);
        let prepared = store.prepare(&shape);
        let writer = store.write(&prepared, RowCount::from(0_usize));
        RelationWriter {
            kinds: self.catalog.kinds(relation),
            writer,
        }
    }

    /// Materializes staged rows from `collector` into store writers and validates file bounds.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] on unrequested relations or unbound file references.
    pub(crate) fn drain_into_writers<S>(
        &self,
        collector: ProjectRowCollector,
        symbols: &Symbols,
        paths: &[FilePath],
        words: &mut Dictionary,
        writers: &mut FxHashMap<Relation, RelationWriter<S::Writer>>,
        partials_out: &mut Vec<CollectedPartial>,
    ) -> Result<(), FileRefusal>
    where
        S: Tables,
    {
        let no_file_raw = u64::from(u32::from(FileId::NO_FILE));
        let mut word_offset = 0_usize;
        let mut cells = Vec::new();
        for staged in collector.rows {
            let width = staged.width.0;
            let row_end = word_offset.saturating_add(width);
            let row_words = collector.words.get(word_offset..row_end).unwrap_or(&[]);
            word_offset = row_end;
            let Some(entry) = writers.get_mut(&staged.relation) else {
                let name: &str = self.catalog.name(staged.relation).into();
                return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                    "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
                ))));
            };
            cells.clear();
            for (&kind, &raw_word) in entry.kinds.iter().zip(row_words.iter()) {
                let raw = raw_word.0;
                let translated = match kind {
                    CellKind::Symbol => {
                        self.interner
                            .intern_language_symbol(symbols, CellWord::from(raw), words)
                    }
                    CellKind::File if raw == no_file_raw || raw == NULL_WORD => {
                        CellWord::from(NULL_WORD)
                    }
                    CellKind::File => {
                        let idx = usize::try_from(raw).unwrap_or(usize::MAX);
                        if idx >= paths.len() {
                            let name: &str = self.catalog.name(staged.relation).into();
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
}

/// Verifies whether a cached population's recorded entry observations still match live state.
pub(crate) fn check_observation_freshness<P>(
    observe: &P,
    observed: &[EntryObservation],
) -> ObservationFreshness
where
    P: FileProject + ?Sized,
{
    if observed.is_empty() {
        return ObservationFreshness::Fresh;
    }
    let paths: Vec<FilePath> = observed.iter().map(|item| item.path.clone()).collect();
    if observe.entries(&paths).as_ref() == observed {
        ObservationFreshness::Fresh
    } else {
        ObservationFreshness::Stale
    }
}

/// Builds the full cache key for closed project collection including root check and input digest.
#[must_use = "Pass ClosedPopulationKey to ClosedPopulations::find or ProjectCollectService::ensure_closed_population."]
fn closed_population_key<S>(
    inputs: &ProjectInputs<'_>,
    inventory_files: &[RequestFile<'_>],
    joined: &JoinedHandovers<S>,
    wanted: &[Relation],
) -> ClosedPopulationKey
where
    S: Tables,
{
    let mut sorted_wanted = wanted.to_vec();
    sorted_wanted.sort_unstable();
    sorted_wanted.dedup();
    ClosedPopulationKey {
        root: inputs.root.clone(),
        authority: OwnedAuthority::from(inputs.authority),
        root_check: inputs.root_check.clone(),
        scope: inputs.scope.clone(),
        given_inventory: inputs.given_inventory.clone(),
        inventory: inputs.inventory.to_vec(),
        wanted: sorted_wanted,
        inputs_digest: DigestState::digest_inventory(inputs, inventory_files, joined),
    }
}

/// Finishes and packs all collected relation writers, releasing every remaining writer on error.
fn pack_collected_writers<S>(
    store: &mut S,
    writers: &mut FxHashMap<Relation, RelationWriter<S::Writer>>,
    wanted: &[Relation],
) -> Result<BTreeMap<Relation, S::Packed>, FileRefusal>
where
    S: Tables,
{
    let mut packed_tables = BTreeMap::new();
    for &rel in wanted {
        if let Some(entry) = writers.remove(&rel) {
            let table = entry.writer.finish();
            let packed = match pack_whole_table(store, &table, Count::from(entry.kinds.len())) {
                Ok(packed) => packed,
                Err(err) => {
                    store.release(table);
                    release_writers(store, writers, wanted);
                    return Err(FileRefusal::Table(err));
                }
            };
            store.release(table);
            let _prev = packed_tables.insert(rel, packed);
        }
    }
    Ok(packed_tables)
}

/// Sub-service owning language, catalog, symbol table, missing-contribution lookup, and
/// instrumentation for closed project population collection and caching.
#[derive(Debug)]
pub(super) struct ProjectCollectService<L, Cat, Sym, M, I, D> {
    /// Shared linked-language port.
    language: Arc<L>,
    /// Writer service owning the shared catalog and symbol table.
    writers: ProjectWriterService<Cat, Sym, D>,
    /// Missing-contribution error provider.
    missing: M,
    /// Measuring adapter for `cross_file.population.*` points.
    instruments: I,
    /// Creates worker dictionaries from frozen words.
    dictionaries: D,
}

impl<L, Cat, Sym, M, I, D> ProjectCollectService<L, Cat, Sym, M, I, D>
where
    L: LanguagePort<Instruments = I>,
    Cat: Catalog,
    Sym: SymbolTable,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    /// Constructs a closed project collection service owning its collaborators.
    pub(super) fn new(
        language: Arc<L>,
        catalog: Arc<Cat>,
        symbols: Arc<Sym>,
        missing: M,
        instruments: I,
        dictionaries: D,
    ) -> Self {
        Self {
            language,
            writers: ProjectWriterService::new(catalog, symbols, dictionaries.clone()),
            missing,
            instruments,
            dictionaries,
        }
    }

    /// Collects per-file notes, manifests, and missing-file refusals for a closed project read.
    fn collect_inventory_inputs<S, O>(
        &self,
        req: &ClosedCollectRequest<'_, S, O>,
    ) -> InventoryInputs
    where
        S: Tables,
    {
        let files_start = self
            .instruments
            .enter(CrossFilePoint::PopulationFiles.into());
        let mut notes = Vec::with_capacity(req.inputs.inventory.len());
        let mut manifests = Vec::new();
        let mut extra_refused = Vec::new();
        for (idx, inv_path) in req.inputs.inventory.iter().enumerate() {
            match req.inventory_files.get(idx) {
                Some(RequestFile::Read { file, .. } | RequestFile::OnDisk { file, .. }) => {
                    if let Some(entry) = req.joined.notes.get(file) {
                        notes.push(FileNote::Written {
                            language: entry.language,
                            notes: entry.bytes.clone(),
                        });
                    } else {
                        notes.push(FileNote::Unwritten);
                    }
                    if let Some(text) = req.joined.manifests.get(file) {
                        manifests.push(ManifestFile {
                            path: inv_path.clone(),
                            text: text.clone(),
                        });
                    }
                }
                Some(RequestFile::Unread { refused, .. }) => {
                    notes.push(FileNote::Unwritten);
                    extra_refused.push(refused.clone());
                }
                Some(RequestFile::Absent { .. }) | None => {
                    notes.push(FileNote::Unwritten);
                    let reason = self.missing.missing_contribution(req.inputs.root, inv_path);
                    extra_refused.push(Refused {
                        path: inv_path.clone(),
                        reason,
                    });
                }
            }
        }
        self.instruments.leave(
            files_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(
                    u64::try_from(req.inputs.inventory.len()).unwrap_or(u64::MAX),
                ),
            }],
        );
        InventoryInputs {
            notes,
            manifests,
            extra_refused,
        }
    }

    /// Probes candidate entries and observes their live entry states for one closed collection pass.
    fn probe_and_observe_entries<S, O>(
        &self,
        req: &ClosedCollectRequest<'_, S, O>,
        inv_inputs: &InventoryInputs,
        wanted: &[Relation],
    ) -> ObservedEntries
    where
        S: Tables,
        O: FileProject,
    {
        let entries_start = self
            .instruments
            .enter(CrossFilePoint::PopulationEntries.into());
        let probe = ProjectToRead {
            root: req.inputs.root,
            repository: repository_kind(req.inputs),
            search_scope: req.inputs.scope,
            given_inventory: req.inputs.given_inventory,
            observed_entries: &ObservedEntries::default(),
            manifests: &inv_inputs.manifests,
            files: req.inputs.inventory,
            notes: &inv_inputs.notes,
            wanted,
        };
        let mut entries = self.language.project_entries(&probe);
        self.instruments.leave(
            entries_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(entries.0.len()).unwrap_or(u64::MAX)),
            }],
        );

        let observe_start = self
            .instruments
            .enter(CrossFilePoint::PopulationObserve.into());
        let observed = observe_sorted_entries(req.observe, &mut entries);
        self.instruments.leave(observe_start, &[]);
        observed
    }

    /// Consume the provider batch only after checking its observation receipt.
    fn collect_validated(
        &self,
        result: Result<ProjectAnswer, LanguageError>,
        observed: &ObservedEntries,
        rows: ProjectFileRows,
    ) -> Result<ValidatedProject, ProjectRefusal> {
        let answer = result.map_err(|error| ProjectRefusal::from(error.to_string()))?;
        if receipt_matches(observed, &answer.observed_entries) == ReceiptCheck::Mismatched {
            return Err(ProjectRefusal::from(MSG_RECEIPT_DIFFERS.to_owned()));
        }
        let collect_start = self
            .instruments
            .enter(CrossFilePoint::PopulationCollect.into());
        let collector = ProjectRowCollector::from(rows);
        self.instruments.leave(collect_start, &[]);
        Ok(ValidatedProject { answer, collector })
    }

    /// Executes one closed project collection pass over the full inventory.
    fn collect_closed_once<S, O>(
        &self,
        store: &mut S,
        req: &ClosedCollectRequest<'_, S, O>,
        wanted: &[Relation],
    ) -> Result<CollectedPopulation<S::Packed>, FileRefusal>
    where
        S: Tables,
        O: FileProject,
    {
        if let ProjectRoot::Refused(msg) = &req.inputs.root_check {
            return Err(FileRefusal::Project(ProjectRefusal::from(
                msg.as_ref().to_owned(),
            )));
        }

        let inv_inputs = self.collect_inventory_inputs(req);
        let observed = self.probe_and_observe_entries(req, &inv_inputs, wanted);

        let numbers_start = self
            .instruments
            .enter(CrossFilePoint::PopulationNumbers.into());
        let mut writers: FxHashMap<Relation, RelationWriter<S::Writer>> = FxHashMap::default();
        for &rel in wanted {
            let _prev = writers.insert(rel, self.writers.open_relation_writer(store, rel));
        }
        self.instruments.leave(
            numbers_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(
                    u64::try_from(req.inputs.inventory.len()).unwrap_or(u64::MAX),
                ),
            }],
        );

        let provider_start = self
            .instruments
            .enter(CrossFilePoint::PopulationProvider.into());
        let read_req = ProjectToRead {
            root: req.inputs.root,
            repository: repository_kind(req.inputs),
            search_scope: req.inputs.scope,
            given_inventory: req.inputs.given_inventory,
            observed_entries: &observed,
            manifests: &inv_inputs.manifests,
            files: req.inputs.inventory,
            notes: &inv_inputs.notes,
            wanted,
        };
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::default();
        let answer_res = self.language.project(&read_req, &mut symbols, &mut rows);
        // Drop cloned notes and manifests immediately after provider resolution finishes so
        // they never coexist with writer draining and table packing.
        let InventoryInputs {
            notes: inv_notes,
            manifests: inv_manifests,
            extra_refused,
        } = inv_inputs;
        drop(inv_notes);
        drop(inv_manifests);
        let collected = self.collect_validated(answer_res, &observed, rows);
        self.instruments.leave(provider_start, &[]);
        let ValidatedProject { answer, collector } = collected.map_err(|reason| {
            release_writers(store, &mut writers, wanted);
            FileRefusal::Project(reason)
        })?;

        let mut all_paths = req.inputs.inventory.to_vec();
        all_paths.extend(answer.unlisted);

        let mut words = self.dictionaries.layer(&FrozenDictionary::default());
        let mut partials = Vec::new();
        if let Err(err) = self.writers.drain_into_writers::<S>(
            collector,
            &symbols,
            &all_paths,
            &mut words,
            &mut writers,
            &mut partials,
        ) {
            release_writers(store, &mut writers, wanted);
            return Err(err);
        }
        drop(symbols);

        let packed_tables = pack_collected_writers(store, &mut writers, wanted)?;

        let mut refused: Vec<Refused> = answer
            .refused
            .into_iter()
            .map(|item| Refused {
                path: item.path,
                reason: item.reason,
            })
            .collect();
        refused.extend(extra_refused);

        Ok(CollectedPopulation {
            tables: packed_tables,
            words: self.dictionaries.freeze(words),
            paths: all_paths,
            partials,
            refused,
            consulted: answer.consulted,
            observed: observed.as_ref().to_vec(),
        })
    }
}

impl<L, Cat, Sym, M, I, D> ProjectCollectServicePort for ProjectCollectService<L, Cat, Sym, M, I, D>
where
    L: LanguagePort<Instruments = I>,
    Cat: Catalog + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    fn ensure_closed_population<S, O>(
        &self,
        store: &mut S,
        req: &ClosedCollectRequest<'_, S, O>,
        retained: &mut ClosedPopulations<S::Packed>,
    ) -> Result<Arc<CollectedPopulation<S::Packed>>, FileRefusal>
    where
        S: Tables,
        O: FileProject,
    {
        let key = closed_population_key(req.inputs, req.inventory_files, req.joined, req.wanted);
        if let Some(cached) = retained.find(&key) {
            if check_observation_freshness(req.observe, &cached.observed)
                == ObservationFreshness::Fresh
            {
                if let Some(promoted) = retained.find_and_promote(&key) {
                    return Ok(promoted);
                }
            } else {
                retained.remove(&key);
            }
        }
        let collected = Arc::new(self.collect_closed_once(store, req, &key.wanted)?);
        retained.insert(key, Arc::clone(&collected));
        Ok(collected)
    }
}
