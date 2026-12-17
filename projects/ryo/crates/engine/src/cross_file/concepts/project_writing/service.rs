//! Write validated project rows into worker tables and per-file slices.
use super::interface::{
    ProjectTablesWriterServicePort, ProjectWritingServicePort, SliceServicePort,
    VisitWriterServicePort,
};
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::population::types::CollectedPartial;
use crate::cross_file::concepts::population::types::PopulationCatalog;
use crate::cross_file::concepts::population::types::RelationFileSlice;
use crate::cross_file::concepts::population::types::VisitDrainTarget;
use crate::cross_file::concepts::population::types::{VisitContext, VisitReadRequest};
use crate::cross_file::concepts::project_collect::types::OpenRelation;
use crate::cross_file::concepts::project_collect::types::ProjectRowCollector;
use crate::cross_file::concepts::project_collect::types::ReceiptCheck;
use crate::cross_file::concepts::project_collect::types::SliceFailure;
use crate::cross_file::constants::EMPTY_RELATION_NAME;
use crate::cross_file::constants::MSG_UNBOUND_PARTIAL_FILE;
use crate::cross_file::constants::MSG_UNBOUND_PROJECT_FILE_PREFIX;
use crate::cross_file::constants::MSG_UNREQUESTED_RELATION_PREFIX;
use crate::cross_file::constants::NULL_WORD;
use crate::cross_file::constants::{MSG_NOT_IN_INVENTORY_SUFFIX, MSG_RECEIPT_DIFFERS};
use crate::cross_file::types::PartialPlace;
use crate::project_tables::types::ProjectFileRead;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::ProjectRefusal;
use crate::scan::types::FileLanguage;
use crate::scan::types::PartialRead;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::{ObservedEntries, ProjectEntries};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::ops::Deref;

/// Stateful writer policy or a borrowing session.
#[derive(Clone)]
pub(super) struct ProjectWritingService<P, B> {
    /// Selected services or the policy borrowed for this session.
    policy: P,
    /// Instrumentation or the destinations bound for this pass.
    binding: B,
}
impl<P, B> From<(P, B)> for ProjectWritingService<P, B> {
    fn from((policy, binding): (P, B)) -> Self {
        Self { policy, binding }
    }
}
/// Selected spelling, symbol and metadata dependencies.
#[derive(Clone)]
struct WritingParts<C, Y, D> {
    catalog: C,
    symbols: Y,
    dictionaries: D,
}
impl<C, Y, D, I, Cat, Sym> ProjectWritingService<WritingParts<C, Y, D>, I>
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
            policy: WritingParts {
                catalog,
                symbols,
                dictionaries,
            },
            binding: instruments,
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
        match self
            .policy
            .symbols
            .text_of(symbols, ByteSlice::default(), sym)
        {
            SymbolText::Text(name) => {
                let text_str: &str = name.into();
                let id = self
                    .policy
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
            .policy
            .catalog
            .columns(relation)
            .iter()
            .map(|&col| ShapeColumn {
                name: ColumnName::from(
                    <&str>::from(self.policy.catalog.column_name(col)).to_owned(),
                ),
                kind: self.policy.catalog.kind(col),
            })
            .collect::<Vec<_>>();
        Shape::from(columns)
    }
}
impl<C, Y, D, I, Cat, Sym> ProjectWritingServicePort
    for ProjectWritingService<WritingParts<C, Y, D>, I>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.binding
    }
    type Slice<'a, K: StoredRead + 'a, W: TableFill + 'a>
        = ProjectWritingService<&'a Self, (Option<&'a K>, &'a mut W)>
    where
        Self: 'a;
    type Visit<'a, O, W, Link, P>
        = ProjectWritingService<
        &'a Self,
        (
            &'a O,
            &'a mut [W],
            &'a VisitContext<Link>,
            &'a PopulationCatalog,
            &'a P,
        ),
    >
    where
        Self: 'a,
        O: FileProject + 'a,
        W: TableFill + 'a,
        Link: LinkedServicePort + 'a,
        P: FormServicePort + 'a;
    type Tables<'a, S: Tables + 'a>
        = ProjectWritingService<&'a Self, (&'a mut S, FxHashMap<Relation, OpenRelation<S::Writer>>)>
    where
        Self: 'a;
}
impl<C, Y, D, I, Cat, Sym, K: StoredRead, W: TableFill> SliceServicePort
    for ProjectWritingService<
        &ProjectWritingService<WritingParts<C, Y, D>, I>,
        (Option<&K>, &mut W),
    >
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
        let (packed, sink) = self.binding;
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
                                let mapped = self.policy.policy.dictionaries.intern(words, bytes);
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
}
impl<C, Y, D, I, Cat, Sym, W: TableFill>
    ProjectWritingService<&ProjectWritingService<WritingParts<C, Y, D>, I>, &mut [W]>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    fn drain_visit_rows(
        self,
        collector: ProjectRowCollector,
        target: &VisitDrainTarget<'_>,
        words: &mut Dictionary,
        partials_out: &mut Vec<PartialRead>,
    ) -> Result<Count, FileRefusal> {
        let fills = self.binding;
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
                    CellKind::Symbol => u64::from(self.policy.intern_language_symbol(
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

impl<C, Y, D, I, Cat, Sym, S: Tables>
    ProjectWritingService<&ProjectWritingService<WritingParts<C, Y, D>, I>, &mut S>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    /// Split a validated relation into one block per contributing path.
    fn slice_table_by_file(
        self,
        rel: Relation,
        kinds: &[CellKind],
        table: S::Table,
        all_paths: &[FilePath],
    ) -> Option<FxHashMap<FilePath, S::Packed>> {
        let store = self.binding;
        let key_col_idx = kinds.iter().position(|&kind| kind == CellKind::File)?;
        let key_col = ColumnNumber::from(u32::try_from(key_col_idx).unwrap_or(u32::MAX));
        let mut by_file: BTreeMap<FilePath, Vec<RowNumber>> = BTreeMap::new();
        {
            let reader = store.read(&table);
            let row_count = usize::from(reader.rows());
            for row_idx in 0_usize..row_count {
                let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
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
                    store.release(table);
                    return None;
                };
                by_file.entry(path.clone()).or_default().push(rn);
            }
        }
        let shape = self.policy.catalog_shape(rel);
        let prepared = store.prepare(&shape);
        let all_cols: Vec<ColumnNumber> = (0_usize..kinds.len())
            .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)))
            .collect();
        let mut file_blocks: FxHashMap<FilePath, S::Packed> = FxHashMap::default();
        for (path, rows) in by_file {
            let mut sub_writer = store.write(&prepared, RowCount::from(rows.len()));
            {
                let reader = store.read(&table);
                sub_writer.gather(
                    all_cols
                        .iter()
                        .map(|&col| rows.iter().map(move |&row| reader.cell(row, col))),
                    RowCount::from(rows.len()),
                );
            }
            let sub_table = sub_writer.finish();
            let Ok(packed) = store.pack(
                &sub_table,
                CellWord::from(0_u64),
                vec![PackedColumn::Original; kinds.len()],
            ) else {
                store.release(sub_table);
                store.release(table);
                return None;
            };
            store.release(sub_table);
            let _prev = file_blocks.insert(path, packed);
        }
        store.release(table);
        Some(file_blocks)
    }
}
impl<C, Y, D, I, Cat, Sym, S: Tables> ProjectTablesWriterServicePort<S>
    for ProjectWritingService<
        &ProjectWritingService<WritingParts<C, Y, D>, I>,
        (&mut S, FxHashMap<Relation, OpenRelation<S::Writer>>),
    >
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    fn open(&mut self, wanted: &[Relation]) {
        let store = &mut *self.binding.0;
        for &relation in wanted {
            let shape = self.policy.catalog_shape(relation);
            let prepared = store.prepare(&shape);
            let writer = store.write(&prepared, RowCount::from(0_usize));
            let _previous = self.binding.1.insert(
                relation,
                OpenRelation {
                    kinds: self.policy.policy.catalog.kinds(relation),
                    writer,
                },
            );
        }
    }
    fn drain_into_writers(
        &mut self,
        collector: ProjectRowCollector,
        symbols: &Symbols,
        paths: &[FilePath],
        words: &mut Dictionary,
        partials_out: &mut Vec<CollectedPartial>,
    ) -> Result<(), FileRefusal> {
        let writers = &mut self.binding.1;
        let no_file_raw = u64::from(u32::from(FileId::NO_FILE));
        let mut word_offset = 0_usize;
        let mut cells = Vec::new();
        for staged in collector.rows {
            let width = staged.width.0;
            let row_end = word_offset.saturating_add(width);
            let row_words = collector.words.get(word_offset..row_end).unwrap_or(&[]);
            word_offset = row_end;
            let Some(entry) = writers.get_mut(&staged.relation) else {
                let name: &str = self.policy.policy.catalog.name(staged.relation).into();
                return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                    "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
                ))));
            };
            cells.clear();
            for (&kind, &raw_word) in entry.kinds.iter().zip(row_words.iter()) {
                let raw = raw_word.0;
                let translated = match kind {
                    CellKind::Symbol => {
                        self.policy
                            .intern_language_symbol(symbols, CellWord::from(raw), words)
                    }
                    CellKind::File if raw == no_file_raw || raw == NULL_WORD => {
                        CellWord::from(NULL_WORD)
                    }
                    CellKind::File => {
                        let idx = usize::try_from(raw).unwrap_or(usize::MAX);
                        if idx >= paths.len() {
                            let name: &str =
                                self.policy.policy.catalog.name(staged.relation).into();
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
    fn release(self, relations: &[Relation]) {
        let (store, mut writers) = self.binding;
        for &rel in relations {
            if let Some(entry) = writers.remove(&rel) {
                let table = entry.writer.finish();
                store.release(table);
            }
        }
    }
    fn pack(mut self, wanted: &[Relation]) -> Result<BTreeMap<Relation, S::Packed>, FileRefusal> {
        let mut packed_tables = BTreeMap::new();
        for &rel in wanted {
            if let Some(entry) = self.binding.1.remove(&rel) {
                let table = entry.writer.finish();
                let packed = match self.binding.0.pack(
                    &table,
                    CellWord::from(0_u64),
                    vec![PackedColumn::Original; entry.kinds.len()],
                ) {
                    Ok(packed) => packed,
                    Err(err) => {
                        self.binding.0.release(table);
                        self.release(wanted);
                        return Err(FileRefusal::Table(err));
                    }
                };
                self.binding.0.release(table);
                let _prev = packed_tables.insert(rel, packed);
            }
        }
        Ok(packed_tables)
    }
    fn slice(
        mut self,
        kept: &[Relation],
        all_paths: &[FilePath],
    ) -> Result<Vec<RelationFileSlice<S::Packed>>, SliceFailure> {
        let mut sliced = Vec::with_capacity(kept.len());
        for &rel in kept {
            let Some(entry) = self.binding.1.remove(&rel) else {
                self.release(kept);
                return Err(SliceFailure::MissingWriter);
            };
            let table = entry.writer.finish();
            let Some(blocks) = ProjectWritingService::from((self.policy, &mut *self.binding.0))
                .slice_table_by_file(rel, entry.kinds, table, all_paths)
            else {
                self.release(kept);
                return Err(SliceFailure::Unpackable);
            };
            sliced.push(RelationFileSlice {
                relation: rel,
                slices: blocks,
            });
        }
        Ok(sliced)
    }
}
impl PopulationCatalog {
    /// Returns column cell kinds for `relation`.
    fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        self.kinds.get(&relation).copied().unwrap_or(&[])
    }

    /// Returns the catalog name of `relation`.
    fn name(&self, relation: Relation) -> NameRef<'static> {
        self.names
            .get(&relation)
            .copied()
            .unwrap_or_else(|| NameRef::from(EMPTY_RELATION_NAME))
    }
}
impl<P> VisitContext<P> {
    /// Borrows this visit context as a zero-clone [`ProjectRequest`] paired with `observed`.
    fn request<'a>(&'a self, observed: &'a ObservedEntries) -> ProjectRequest<'a> {
        ProjectRequest {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: observed,
            manifests: &[],
            files: &self.files,
            notes: &[],
            wanted: &self.wanted,
        }
    }
}
impl<
    'a,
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
>
    ProjectWritingService<
        &'a ProjectWritingService<WritingParts<C, Y, D>, I>,
        (
            &'a O,
            &'a mut [W],
            &'a VisitContext<Link>,
            &'a PopulationCatalog,
            &'a P,
        ),
    >
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    fn empty_visits(self, req: &VisitReadRequest<'_>) {
        let catalog = self.binding.3;
        for (&idx, &rel) in req.visit_indices.iter().zip(req.visit_rels) {
            if let Some(sink) = self.binding.1.get_mut(usize::from(idx)) {
                for _ in catalog.kinds.get(&rel).copied().unwrap_or(&[]) {
                    let mut buf = sink.take();
                    buf.clear();
                    sink.column(buf);
                }
            }
        }
    }
}
impl<
    'a,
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
    for ProjectWritingService<
        &'a ProjectWritingService<WritingParts<C, Y, D>, I>,
        (
            &'a O,
            &'a mut [W],
            &'a VisitContext<Link>,
            &'a PopulationCatalog,
            &'a P,
        ),
    >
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
        let visit = self.binding.2;
        let at_idx = visit
            .files
            .binary_search_by(|listed| listed.as_ref().cmp(req.path.as_ref()))
            .map_err(|_pos| {
                FileRefusal::Project(ProjectRefusal::from(format!(
                    "{}{MSG_NOT_IN_INVENTORY_SUFFIX}",
                    req.path.as_ref()
                )))
            })?;
        let at_id = CheckedFileId::try_from(Count::from(at_idx))
            .map_err(FileRefusal::Table)?
            .0;
        let conn = match req.language {
            FileLanguage::Unclaimed => None,
            FileLanguage::Claimed(lang_num) => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                visit.connections.get(lang_idx)
            }
        };
        let Some(conn) = conn else {
            self.empty_visits(req);
            result.visit_projects = Count::from(1_usize);
            return Ok(Count::from(0_usize));
        };

        let engine = conn.as_ref();
        if engine.per_file_support() == PerFileSupport::Unsupported {
            self.empty_visits(req);
            return Ok(Count::from(0_usize));
        }
        let empty_observed = ObservedEntries::default();
        let base_request = visit.request(&empty_observed);
        let mut entries = ProjectEntries::default();
        engine.file_entries(&base_request, at_id, req.notes, &mut entries);
        entries.0.sort_unstable();
        entries.0.dedup();
        let observed = if entries.0.is_empty() {
            ObservedEntries::default()
        } else {
            self.binding.0.entries(&entries.0)
        };
        let mut symbols = Symbols::default();
        let mut staged = ProjectFileRows::default();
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
                let collector = ProjectRowCollector::from((self.binding.4, staged));
                let target = VisitDrainTarget {
                    catalog: self.binding.3,
                    symbols: &symbols,
                    inventory_at: at_id,
                    target_file: req.file,
                    visit_rels: req.visit_rels,
                    visit_indices: req.visit_indices,
                };
                let rows = ProjectWritingService::from((self.policy, self.binding.1))
                    .drain_visit_rows(collector, &target, words, &mut result.partial)?;
                result.visit_projects = Count::from(1_usize);
                Ok(rows)
            }
            Err(ProjectError::Unsupported) => {
                self.empty_visits(req);
                Ok(Count::from(0_usize))
            }
            Err(err) => Err(FileRefusal::Project(ProjectRefusal::from(err.to_string()))),
        }
    }
}
