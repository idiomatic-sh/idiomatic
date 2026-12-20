//! Write validated project rows into worker tables and per-file slices.
use super::types::CollectedPartials;
use super::types::PackedProjectTables;
use super::types::VisitRowPlan;
use crate::cross_file::concepts::population::types::RelationFileSlices;
use crate::cross_file::concepts::population::types::{
    PopulationCatalog, RelationFileSlice, VisitContext, VisitDrainTarget, VisitReadRequest,
};
use crate::cross_file::concepts::project_collect::types::{
    ObservedBatch, OpenRelation, ProjectRowCollector, RawWord, ReceiptCheck, SliceFailure,
};
use crate::cross_file::concepts::project_writing::interface::{
    ProjectTablesWriterServicePort, ProjectWritingServicePort, SliceServicePort,
    VisitWriterServicePort,
};
use crate::cross_file::constants::{
    MSG_RECEIPT_DIFFERS, MSG_UNBOUND_PARTIAL_FILE, MSG_UNBOUND_PROJECT_FILE_PREFIX,
    MSG_UNREQUESTED_RELATION_PREFIX, NULL_WORD,
};
use crate::cross_file::types::{CollectedPartial, PartialPlace};
use crate::project_tables::types::ProjectFileRead;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::FileLanguage;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::types::{ByteSlice, FilePath, ObservedEntries, ProjectEntries};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::TableOrdinal;
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, PackedColumn, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::ops::Deref;

mod visit;

/// Selected spelling, schema, and instrumentation policy for project row materialization.
#[derive(Clone)]
pub(super) struct ProjectWritingService<C, Y, D, I> {
    /// Relation schemas.
    catalog: C,
    /// Project symbol resolution.
    symbols: Y,
    /// Dictionary operations.
    dictionaries: D,
    /// Instrumentation observer.
    instruments: I,
}

/// Packed-slice writer borrowing a packed relation block and destination column sink.
pub(super) struct ProjectSliceWriter<'a, Owner, K, W> {
    /// Owning project-writing service.
    owner: &'a Owner,
    /// Optional packed slice for the requested file.
    packed: Option<&'a K>,
    /// Destination column fill sink.
    sink: &'a mut W,
}

/// Live in-visit writer borrowing project engine context and column fill sinks.
pub(super) struct ProjectVisitWriter<'a, Owner, O, W, Link, P> {
    /// Owning project-writing service.
    owner: &'a Owner,
    /// Live entry observer for receipt verification.
    observe: &'a O,
    /// Per-relation column fill sinks indexed for the visit.
    fills: &'a mut [W],
    /// Shared visit connections and inventory metadata.
    visit: &'a VisitContext<Link>,
    /// Snapshot of catalog column kinds and names.
    catalog: &'a PopulationCatalog,
    /// Typed row projector.
    projector: &'a P,
}

/// Worker-store relation table writer opening and draining project rows.
pub(super) struct ProjectTablesWriter<'a, Owner, S: Tables> {
    /// Owning project-writing service.
    owner: &'a Owner,
    /// Target worker table store.
    store: &'a mut S,
    /// Open store table writers keyed by catalog relation.
    writers: FxHashMap<Relation, OpenRelation<S::Writer>>,
}

impl<C, Y, D, I, Cat, Sym> ProjectWritingService<C, Y, D, I>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    /// Bind the selected spelling and relation policies.
    pub(super) fn new(catalog: C, symbols: Y, dictionaries: D, instruments: I) -> Self {
        Self {
            catalog,
            symbols,
            dictionaries,
            instruments,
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

    /// Encodes one raw visit cell word according to column `kind`.
    fn encode_visit_cell(
        &self,
        kind: CellKind,
        raw: RawWord,
        symbols: &Symbols,
        target_file: CellWord,
        no_file: CellWord,
        words: &mut Dictionary,
    ) -> CellWord {
        let word = CellWord::from(raw.0);
        match kind {
            CellKind::Symbol => self.intern_language_symbol(symbols, word, words),
            CellKind::File if word == no_file || raw.0 == NULL_WORD => CellWord::from(NULL_WORD),
            CellKind::File => target_file,
            CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => word,
        }
    }
}

impl<'a, Owner, K, W> ProjectSliceWriter<'a, Owner, K, W> {
    /// Binds project-writing service, optional packed slice, and fill sink.
    pub(super) fn with(owner: &'a Owner, packed: Option<&'a K>, sink: &'a mut W) -> Self {
        Self {
            owner,
            packed,
            sink,
        }
    }
}

impl<'a, Owner, O, W, Link, P> ProjectVisitWriter<'a, Owner, O, W, Link, P> {
    /// Binds project-writing service, entry observer, fill sinks, visit context, catalog, and projector.
    pub(super) fn with(
        owner: &'a Owner,
        observe: &'a O,
        fills: &'a mut [W],
        visit: &'a VisitContext<Link>,
        catalog: &'a PopulationCatalog,
        projector: &'a P,
    ) -> Self {
        Self {
            owner,
            observe,
            fills,
            visit,
            catalog,
            projector,
        }
    }
}

impl<'a, Owner, S: Tables> ProjectTablesWriter<'a, Owner, S> {
    /// Binds project-writing service, worker table store, and open relation writer map.
    pub(super) fn with(
        owner: &'a Owner,
        store: &'a mut S,
        writers: FxHashMap<Relation, OpenRelation<S::Writer>>,
    ) -> Self {
        Self {
            owner,
            store,
            writers,
        }
    }
}

impl<'a, Owner, K, W> From<(&'a Owner, (Option<&'a K>, &'a mut W))>
    for ProjectSliceWriter<'a, Owner, K, W>
{
    fn from((owner, (packed, sink)): (&'a Owner, (Option<&'a K>, &'a mut W))) -> Self {
        Self::with(owner, packed, sink)
    }
}

impl<'a, Owner, O, W, Link, P>
    From<(
        &'a Owner,
        (
            &'a O,
            &'a mut [W],
            &'a VisitContext<Link>,
            &'a PopulationCatalog,
            &'a P,
        ),
    )> for ProjectVisitWriter<'a, Owner, O, W, Link, P>
{
    fn from(
        (owner, (observe, fills, visit, catalog, projector)): (
            &'a Owner,
            (
                &'a O,
                &'a mut [W],
                &'a VisitContext<Link>,
                &'a PopulationCatalog,
                &'a P,
            ),
        ),
    ) -> Self {
        Self::with(owner, observe, fills, visit, catalog, projector)
    }
}

impl<'a, Owner, S: Tables>
    From<(
        &'a Owner,
        (&'a mut S, FxHashMap<Relation, OpenRelation<S::Writer>>),
    )> for ProjectTablesWriter<'a, Owner, S>
{
    fn from(
        (owner, (store, writers)): (
            &'a Owner,
            (&'a mut S, FxHashMap<Relation, OpenRelation<S::Writer>>),
        ),
    ) -> Self {
        Self::with(owner, store, writers)
    }
}

impl<C, Y, D, I, Cat, Sym> ProjectWritingServicePort for ProjectWritingService<C, Y, D, I>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    type Kit = I;
    fn writing_observer(&self) -> &I {
        &self.instruments
    }
    type Slice<'a, K: StoredRead + 'a, W: TableFill + 'a>
        = ProjectSliceWriter<'a, Self, K, W>
    where
        Self: 'a;
    type Visit<'a, O, W, Link, P>
        = ProjectVisitWriter<'a, Self, O, W, Link, P>
    where
        Self: 'a,
        O: FileProject + 'a,
        W: TableFill + 'a,
        Link: LinkedServicePort + 'a,
        P: FormServicePort + 'a;
    type Tables<'a, S: Tables + 'a>
        = ProjectTablesWriter<'a, Self, S>
    where
        Self: 'a;
}

impl<C, Y, D, I, Cat, Sym, K: StoredRead, W: TableFill> SliceServicePort
    for ProjectSliceWriter<'_, ProjectWritingService<C, Y, D, I>, K, W>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    fn write_packed_slice(
        self,
        kinds: &[CellKind],
        source_words: &FrozenDictionary,
        target_file: FileId,
        words: &mut Dictionary,
    ) -> Count {
        let row_count = self
            .packed
            .map_or(0_usize, |block| usize::from(block.rows()));
        let file_word = CellWord::from(u64::from(u32::from(target_file)));
        let null_cell = CellWord::from(NULL_WORD);
        for (col_idx, &kind) in kinds.iter().enumerate() {
            let mut column_cells = self.sink.take();
            column_cells.0.clear();
            column_cells.0.reserve(row_count);
            if let Some(block) = self.packed {
                let col_num = ColumnNumber::from(TableOrdinal::from_index(col_idx).0);
                for row_idx in 0_usize..row_count {
                    let row_num = RowNumber::from(TableOrdinal::from_index(row_idx).0);
                    let raw = block.cell(row_num, col_num);
                    let out_cell = match kind {
                        CellKind::File if u64::from(raw) == NULL_WORD => null_cell,
                        CellKind::File => file_word,
                        CellKind::Symbol => {
                            if u64::from(raw) == NULL_WORD {
                                null_cell
                            } else if let Ok(id) = u32::try_from(u64::from(raw)) {
                                let bytes = TextBytes::from(&source_words[TextId::from(id)]);
                                let mapped = self.owner.dictionaries.intern(words, bytes);
                                CellWord::from(u64::from(u32::from(mapped)))
                            } else {
                                null_cell
                            }
                        }
                        CellKind::Node | CellKind::Span | CellKind::Number | CellKind::Flag => raw,
                    };
                    column_cells.0.push(out_cell);
                }
            }
            self.sink.column(column_cells);
        }
        Count::from(row_count)
    }
}

impl<C, Y, D, I, Cat, Sym, S: Tables> ProjectTablesWriterServicePort<S>
    for ProjectTablesWriter<'_, ProjectWritingService<C, Y, D, I>, S>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    fn open(&mut self, wanted: &[Relation]) {
        let start = ProjectWritingServicePort::writing_observer(self.owner)
            .enter(concat!(module_path!(), stringify!(::open)).into());
        for &relation in wanted {
            let shape = self.owner.catalog_shape(relation);
            let prepared = self.store.prepare(&shape);
            let writer = self.store.write(&prepared, RowCount::from(0_usize));
            let _previous = self.writers.insert(
                relation,
                OpenRelation {
                    kinds: self.owner.catalog.kinds(relation),
                    writer,
                },
            );
        }
        ProjectWritingServicePort::writing_observer(self.owner).leave(start, &[]);
    }

    fn drain_into_writers(
        &mut self,
        collector: ProjectRowCollector,
        symbols: &Symbols,
        paths: &[FilePath],
        words: &mut Dictionary,
        partials_out: &mut CollectedPartials,
    ) -> Result<(), FileRefusal> {
        let no_file_raw = u64::from(u32::from(FileId::NO_FILE));
        let mut word_offset = 0_usize;
        let mut cells = Vec::new();
        for staged in collector.rows {
            let width = staged.width.0;
            let row_end = word_offset.saturating_add(width);
            let row_words = collector.words.get(word_offset..row_end).unwrap_or(&[]);
            word_offset = row_end;
            let Some(entry) = self.writers.get_mut(&staged.relation) else {
                let name: &str = self.owner.catalog.name(staged.relation).into();
                return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                    "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
                ))));
            };
            cells.clear();
            for (&kind, &raw_word) in entry.kinds.iter().zip(row_words.iter()) {
                let raw = raw_word.0;
                let translated = match kind {
                    CellKind::Symbol => {
                        self.owner
                            .intern_language_symbol(symbols, CellWord::from(raw), words)
                    }
                    CellKind::File if raw == no_file_raw || raw == NULL_WORD => {
                        CellWord::from(NULL_WORD)
                    }
                    CellKind::File => {
                        let idx = usize::try_from(raw).unwrap_or(usize::MAX);
                        if idx >= paths.len() {
                            let name: &str = self.owner.catalog.name(staged.relation).into();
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
            partials_out.0.push(CollectedPartial {
                relation: partial.relation,
                at: place,
                cause: partial.cause,
                lacking: partial.missing,
            });
        }
        Ok(())
    }

    fn release(self, relations: &[Relation]) {
        let Self {
            store, mut writers, ..
        } = self;
        for &rel in relations {
            if let Some(entry) = writers.remove(&rel) {
                let table = entry.writer.finish();
                store.release(table);
            }
        }
    }

    fn pack_relations(
        mut self,
        wanted: &[Relation],
    ) -> Result<PackedProjectTables<S::Packed>, FileRefusal> {
        let mut packed_tables = PackedProjectTables(BTreeMap::new());
        for &rel in wanted {
            if let Some(entry) = self.writers.remove(&rel) {
                let table = entry.writer.finish();
                let packed = match self.store.pack(
                    &table,
                    CellWord::from(0_u64),
                    std::iter::repeat_with(|| PackedColumn::Original).take(entry.kinds.len()),
                ) {
                    Ok(packed) => packed,
                    Err(err) => {
                        self.store.release(table);
                        self.release(wanted);
                        return Err(FileRefusal::Table(err));
                    }
                };
                self.store.release(table);
                let _prev = packed_tables.0.insert(rel, packed);
            }
        }
        Ok(packed_tables)
    }

    fn slice(
        mut self,
        kept: &[Relation],
        all_paths: &[FilePath],
    ) -> Result<RelationFileSlices<S::Packed>, SliceFailure> {
        let mut sliced = Vec::with_capacity(kept.len());
        for &rel in kept {
            let Some(entry) = self.writers.remove(&rel) else {
                self.release(kept);
                return Err(SliceFailure::MissingWriter);
            };
            let table = entry.writer.finish();
            let (Ok(width), Some(key_col_idx)) = (
                u32::try_from(entry.kinds.len()),
                entry.kinds.iter().position(|&kind| kind == CellKind::File),
            ) else {
                self.store.release(table);
                self.release(kept);
                return Err(SliceFailure::Unpackable);
            };
            // The width check above bounds every column position.
            let key_col = ColumnNumber::from(TableOrdinal::from_index(key_col_idx).0);
            let mut by_file: BTreeMap<FilePath, Vec<RowNumber>> = BTreeMap::new();
            let bad_path = {
                let reader = self.store.read(&table);
                let row_count = usize::from(reader.rows());
                let mut invalid = false;
                for row_idx in 0_usize..row_count {
                    let Ok(row) = u32::try_from(row_idx) else {
                        invalid = true;
                        break;
                    };
                    let rn = RowNumber::from(row);
                    let file_raw = u64::from(reader.cell(rn, key_col));
                    let path = if file_raw == NULL_WORD {
                        None
                    } else {
                        match usize::try_from(file_raw) {
                            Ok(idx) => all_paths.get(idx),
                            Err(_) => None,
                        }
                    };
                    let Some(path) = path else {
                        invalid = true;
                        break;
                    };
                    by_file.entry(path.clone()).or_default().push(rn);
                }
                invalid
            };
            if bad_path {
                self.store.release(table);
                self.release(kept);
                return Err(SliceFailure::Unpackable);
            }
            let shape = self.owner.catalog_shape(rel);
            let prepared = self.store.prepare(&shape);
            let all_cols: Vec<ColumnNumber> = (0..width).map(ColumnNumber::from).collect();
            let mut blocks: FxHashMap<FilePath, S::Packed> = FxHashMap::default();
            for (path, rows) in by_file {
                let mut sub_writer = self.store.write(&prepared, RowCount::from(rows.len()));
                {
                    let reader = self.store.read(&table);
                    sub_writer.gather(
                        all_cols
                            .iter()
                            .map(|&col| rows.iter().map(move |&row| reader.cell(row, col))),
                        RowCount::from(rows.len()),
                    );
                }
                let sub_table = sub_writer.finish();
                let Ok(packed) = self.store.pack(
                    &sub_table,
                    CellWord::from(0_u64),
                    std::iter::repeat_with(|| PackedColumn::Original).take(entry.kinds.len()),
                ) else {
                    self.store.release(sub_table);
                    self.store.release(table);
                    self.release(kept);
                    return Err(SliceFailure::Unpackable);
                };
                self.store.release(sub_table);
                let _prev = blocks.insert(path, packed);
            }
            self.store.release(table);
            sliced.push(RelationFileSlice {
                relation: rel,
                slices: blocks,
            });
        }
        Ok(RelationFileSlices(sliced))
    }
}

impl<Owner, O, W, Link, P> ProjectVisitWriter<'_, Owner, O, W, Link, P>
where
    W: TableFill,
{
    /// Emits an empty column batch for each requested in-visit relation when no live rows are read.
    fn clear_empty_fills(self, req: &VisitReadRequest<'_>) {
        for (&idx, &rel) in req.visit_indices.iter().zip(req.visit_rels) {
            let Some(sink) = self.fills.get_mut(usize::from(idx)) else {
                continue;
            };
            for _ in self.catalog.kinds.get(&rel).copied().unwrap_or(&[]) {
                let mut buf = sink.take();
                buf.0.clear();
                sink.column(buf);
            }
        }
    }
}

impl<
    C,
    Y,
    D,
    I,
    Cat,
    Sym,
    O: FileProject,
    W: TableFill,
    Link: LinkedServicePort,
    P: FormServicePort,
> VisitWriterServicePort
    for ProjectVisitWriter<'_, ProjectWritingService<C, Y, D, I>, O, W, Link, P>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    /// Executes live in-visit `ProjectEngine::file_rows` for one file and drains into `fills`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] on missing inventory path, receipt mismatch, or engine error.
    fn read_visit_tables(
        self,
        req: &VisitReadRequest<'_>,
        words: &mut Dictionary,
        result: &mut ProjectFileRead,
    ) -> Result<Count, FileRefusal> {
        let visit = self.visit;
        let at_id = visit::resolve_inventory_file_id(&visit.files, req.path)?;
        let conn = match req.language {
            FileLanguage::Unclaimed => None,
            FileLanguage::Claimed(lang_num) => visit
                .connections
                .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX)),
        };
        let (written, count_empty_project) = match conn {
            Some(conn) if conn.as_ref().per_file_support() != PerFileSupport::Unsupported => {
                let engine = conn.as_ref();
                let empty_observed = ObservedEntries::default();
                let base_request = visit::visit_request(visit, &empty_observed);
                let mut entries = ProjectEntries::default();
                engine.file_entries(&base_request, at_id, req.notes, &mut entries);
                let observed = ObservedBatch::from((self.observe, &mut entries)).0;
                let (mut symbols, mut staged) = (Symbols::default(), ProjectFileRows::default());
                match engine.file_rows(
                    &base_request,
                    at_id,
                    req.notes,
                    &observed,
                    &mut symbols,
                    &mut staged,
                ) {
                    Ok(resolved) => {
                        if ReceiptCheck::from((&observed, resolved.observed_entries.as_slice()))
                            == ReceiptCheck::Mismatched
                        {
                            return Err(FileRefusal::Project(ProjectRefusal::from(
                                MSG_RECEIPT_DIFFERS.to_owned(),
                            )));
                        }
                        let collector = ProjectRowCollector::from((self.projector, staged));
                        let target = VisitDrainTarget {
                            catalog: self.catalog,
                            inventory_at: at_id,
                            visit_rels: req.visit_rels,
                        };
                        let VisitRowPlan { per_rel, rows } = visit::validate_and_index_visit_rows(
                            &collector,
                            &target,
                            &mut result.partial,
                        )?;
                        let no_file = CellWord::from(u64::from(u32::from(FileId::NO_FILE)));
                        let target_file = CellWord::from(u64::from(u32::from(req.file)));
                        for (rel_pos, (&rel, &fill_idx)) in
                            req.visit_rels.iter().zip(req.visit_indices).enumerate()
                        {
                            let Some(sink) = self.fills.get_mut(usize::from(fill_idx)) else {
                                continue;
                            };
                            let row_offsets = per_rel.get(rel_pos).map_or(&[][..], Vec::as_slice);
                            for (col_idx, &kind) in
                                visit::catalog_kinds(self.catalog, rel).iter().enumerate()
                            {
                                let mut buf = sink.take();
                                buf.0.clear();
                                buf.0.reserve(row_offsets.len());
                                for &row_start in row_offsets {
                                    let raw = collector
                                        .words
                                        .get(usize::from(row_start).saturating_add(col_idx))
                                        .copied()
                                        .unwrap_or(RawWord(NULL_WORD));
                                    buf.0.push(self.owner.encode_visit_cell(
                                        kind,
                                        raw,
                                        &symbols,
                                        target_file,
                                        no_file,
                                        words,
                                    ));
                                }
                                sink.column(buf);
                            }
                        }
                        result.visit_projects = Count::from(1_usize);
                        (Some(rows), false)
                    }
                    Err(ProjectError::Unsupported) => (None, false),
                    Err(err) => {
                        return Err(FileRefusal::Project(ProjectRefusal::from(err.to_string())));
                    }
                }
            }
            Some(_) => (None, false),
            None => (None, true),
        };
        if let Some(rows) = written {
            return Ok(rows);
        }
        if count_empty_project {
            result.visit_projects = Count::from(1_usize);
        }
        self.clear_empty_fills(req);
        Ok(Count::from(0_usize))
    }
}
