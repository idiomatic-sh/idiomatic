//! Private language double and DHAT allocation comparison for `tests/allocation.rs` (`tests.tsv:50`).

use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Catalog as _, CatalogService, Cells as _, CellsService,
    ColumnNumber, ColumnRead as _, Connection as _, ConnectionService, Count, Coverage, Demand,
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, Dictionary, ElementForm, EmbeddedMapping,
    EmbeddedText, Expansions, FactAnswer, FactSource, FieldNames, FieldRequest, FileCompleteness,
    FileFacts, FileId, FilePath, FileProject, FileRelation, FileRows, FileTree, FileTreeWriter,
    FileVisit, Fill, FillCompleteness, FillExtent, Fillers, FixedNames, Function, FunctionRow,
    KindBits, LanguageNaming, NO_FIELD, NameText, NamedRequest, NoteRequest, NumberedConsumer,
    NumberedFile, NumberedWalk, ObservedEntries, ObservedEntryState, Off, Offset,
    OptionalCapability, ParseConfigurationIdentity, Position, ProjectSearchScope, ProjectUse,
    Recognition, Relation, RelationNeeds, RenderOutcome, RenderRequest, RowNumber, Rows,
    SkippedDirectory, SourcePath, SourceWords, Symbol, Symbols, SyntaxAcceptance,
    SyntaxCompleteness, TableFill, TextCarriage, TreeImpact, TreeRead as _, TreeText as _,
    TreeWrite as _, TypedReader as _, UnknownName, WalkError, WalkKinds, WalkRequest,
    WalkVocabulary,
};
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    RowCount, Shape, ShapeColumn, StoreFactory as _, StoredRead as _, TableColumns as _,
    TableWrite as _, Tables, WorkerShare,
};
use std::path::Path;

/// Number of paired warm-up iterations before measuring.
const WARMUPS: usize = 3;
/// Number of measured iterations for both reading and parser-only baseline.
const ITERATIONS: usize = 20;
/// Sample source parsed on every iteration.
const SAMPLE: &[u8] = b"fn one() {}\nfn two() {}\n";
/// Grammar kind for the root node.
const KIND_ROOT: u16 = 1;
/// Grammar kind for an implied declaration group.
const KIND_IMPLIED: u16 = 2;
/// Grammar kind for a function token.
const KIND_TOKEN: u16 = 3;
/// Grammar kind for an embedded annotation root.
const KIND_EMBEDDED: u16 = 4;

/// A language whose library parse allocates a scratch buffer in every file, and whose reader allocates per element or not.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AllocatingLanguage {
    /// Whether the reader allocates a heap block for every element it visits.
    pub greedy_reader: bool,
}

/// Per-file state lent to `Function` filling during one walk.
pub(crate) struct AllocatingFile<'f> {
    /// Finished file tree lent for this file.
    tree: &'f FileTree,
    /// File identifier being walked.
    file: FileId,
    /// Whether to allocate per element while filling `function`.
    greedy: bool,
}

/// Filler item for `function`: allocates nothing when quiet and one block per element when greedy.
struct FunctionFiller;

ryo_language::fills! {
    FunctionFiller => Function, walk(AllocatingLanguage) |file, _words, rows| {
        for index in 0..usize::from(file.tree.element_count()) {
            if file.greedy { drop(std::hint::black_box(Box::new(0_u8))); }
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            if file.tree.form_of(at) == ElementForm::Token && file.tree.kind_of(at) == KindBits::from(KIND_TOKEN) {
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: Symbol::from(1_u32),
                    file: file.file,
                    span: file.tree.span_of(at),
                });
            }
        }
    }
}

/// Emits `no_filler!` stubs for every catalog relation other than `function`.
macro_rules! all_but_function_item {
    (function $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { ryo_language::no_filler!($module $($rest)*); };
}

/// Expands `all_but_function_item!` across all catalog groups.
macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(all_but_function_item, $module); )* )*
    };
}

/// Expands compact trait method implementations.
macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl Fillers for AllocatingLanguage {
    type File<'f> = AllocatingFile<'f>;
    ryo_language::each_relation!(all_but_function);

    compact_methods! {
        fn function(file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            ConnectionService.filled::<FunctionFiller>(file, words, demand, rows)
        }
        fn completeness(_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(relation: Relation) -> Coverage {
            if relation == Relation::Function { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(_: &mut Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn named(_: &mut Self::File<'_>, request: NamedRequest<'_, '_>, _: &mut [&mut dyn TableFill]) -> Vec<Result<FileRows, WalkError>> {
            request.relations.iter().map(|_| Err(WalkError::Unsupported)).collect()
        }
        fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
        fn render(_: &mut Self::File<'_>, _: RenderRequest<'_>, _: &mut Dictionary) -> Result<RenderOutcome, WalkError> {
            Ok(RenderOutcome::NotApplicable)
        }
        fn spells(kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_TOKEN) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary() -> WalkVocabulary {
            WalkVocabulary {
                kinds: WalkKinds(vec![
                    NameText::from("blank"), NameText::from("root"), NameText::from("implied"),
                    NameText::from("function"), NameText::from("embedded"),
                ]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames(vec![NameText::from("fn")]),
            }
        }
    }
}

/// Writes one unfielded token of `kind` spanning `start..end`.
fn write_token(tree: &mut FileTreeWriter<'_>, kind: u16, start: u32, end: u32) {
    tree.token(
        KindBits::from(kind),
        NO_FIELD,
        Offset::from(start),
        Offset::from(end),
    );
}

/// Runs the library parse traversal over `bytes` into `tree`, allocating one library scratch buffer per file.
fn library_parse(bytes: ByteSlice<'_>, tree: &mut FileTreeWriter<'_>) {
    let raw = <&[u8]>::from(bytes);
    let scratch = Vec::<u8>::with_capacity(raw.len() + 64_usize);
    drop(std::hint::black_box(scratch));

    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let zero = Offset::from(0_u32);
    tree.enter_node(KindBits::from(KIND_ROOT), NO_FIELD, zero);
    tree.enter_implied_node(KindBits::from(KIND_IMPLIED), NO_FIELD);
    write_token(tree, KIND_TOKEN, 3_u32, 6_u32);
    write_token(tree, KIND_TOKEN, 15_u32, 18_u32);
    tree.leave_node(end);
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("alloc-check"),
    };
    let note = NameText::from("sample-note");
    tree.diagnose_with_metadata(zero, Offset::from(2_u32), note, meta);
    tree.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    tree.leave_node(end);

    let embedded = EmbeddedText {
        text: NameText::from("ann"),
        mapping: EmbeddedMapping::WholeHost,
    };
    let root = tree.embed(Position::from(0_u32), embedded);
    assert_eq!(u32::from(root.0), 4_u32, "embedded segment follows");
    tree.enter_node(KindBits::from(KIND_EMBEDDED), NO_FIELD, zero);
    write_token(tree, KIND_EMBEDDED, 0_u32, 3_u32);
    tree.leave_node(Offset::from(3_u32));
}

impl WalkUseCase for AllocatingLanguage {
    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(5_usize.to_le_bytes());

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"allocating-double-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
        fn walk(&self, request: WalkRequest<'_>, _needs: RelationNeeds<'_>, tree: &mut FileTreeWriter<'_>, _scratch: &mut Self::Scratch, visit: &mut impl FileVisit) -> Result<(), WalkError> {
            library_parse(request.source, tree);
            let finished = ryo_tree::tree_write::service::finished(tree);
            let mut state = AllocatingFile { tree: finished, file: request.file, greedy: self.greedy_reader };
            let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
            visit.visit(FileFacts { file: request.file, path: request.path, tree: finished, source: request.source, facts: &mut facts });
            Ok(())
        }
    }
}

/// No-op `FileProject` double for single-file allocation walks.
struct NoProject(ProjectSearchScope);
impl FileProject for NoProject {
    compact_methods! {
        fn entry(&self, _: &Path) -> ObservedEntryState { ObservedEntryState::Unknown }
        fn entries(&self, _: &[FilePath]) -> ObservedEntries { ObservedEntries::default() }
        fn search_scope(&self) -> &ProjectSearchScope { &self.0 }
    }
}

/// Consumer filling `Relation::Function` into a pooled `ryo_store` writer.
struct PooledFunctionConsumer<'s, T>
where
    T: Tables,
{
    /// Worker store lending pooled column buffers.
    store: &'s mut T,
    /// Prepared 4-column shape of `Relation::Function`.
    shape: &'s T::Prepared,
    /// Whether to materialize and inspect the table (enabled on warmup, disabled during pure fill measurement).
    verify_rows: bool,
    /// Number of rows filled on the most recent verified file.
    last_rows: usize,
    /// Whether the most recent tree recorded `SyntaxAcceptance::Accepted`.
    last_accepted: bool,
    /// Number of diagnostics on the most recent tree.
    last_diagnostics: usize,
}

impl<T> NumberedConsumer for PooledFunctionConsumer<'_, T>
where
    T: Tables,
{
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, _symbols: &mut Symbols)
    where
        F: FactSource,
    {
        self.last_accepted = file.tree.acceptance_of() == SyntaxAcceptance::Accepted;
        self.last_diagnostics = usize::from(file.tree.syntax_error_count());
        let mut writer = self.store.write(self.shape, RowCount::from(4_usize));
        let ans = file.facts.fill(
            Relation::Function,
            &Demand::Exists,
            file.fact_words,
            &mut writer,
        );
        assert_eq!(
            ans,
            FactAnswer::Answered(FillExtent::Asked),
            "function fills"
        );
        if self.verify_rows {
            let table = writer.finish();
            let reader = self.store.read(&table);
            let rows = usize::from(reader.rows());
            if rows > 0_usize {
                let _first = reader
                    .column(ColumnNumber::from(0_u32))
                    .at(RowNumber::from(0_u32));
            }
            self.last_rows = rows;
            self.store.release(table);
        }
    }
}

/// Builds the `Shape` of `Relation::Function` from the catalog.
fn function_shape() -> Shape {
    let cols = CatalogService
        .columns(Relation::Function)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: CatalogService.kind(column),
        });
    Shape::from(cols.collect::<Vec<_>>())
}

/// Runs `step` `count` times, returning total DHAT heap blocks allocated or `None` on failure.
fn measure_blocks(count: usize, mut step: impl FnMut() -> bool) -> Option<u64> {
    let before = dhat::HeapStats::get().total_blocks;
    for _ in 0..count {
        if !step() {
            return None;
        }
    }
    Some(dhat::HeapStats::get().total_blocks - before)
}

/// Runs the parser-only baseline over `source` into `tree`.
fn run_baseline(tree: &mut FileTree, source: ByteSlice<'_>) -> bool {
    let mut writer = ryo_tree::tree_write::service::writer(tree, AllocatingLanguage::KIND_COUNT);
    library_parse(source, &mut writer);
    let finished = ryo_tree::tree_write::service::finished(&mut writer);
    let accepted = finished.acceptance_of();
    assert_eq!(accepted, SyntaxAcceptance::Accepted, "baseline acceptance");
    true
}

/// Runs the allocation row over `language` and returns whether reading allocates no more blocks than the library parse.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "matches allocation-test template call site passing &AllocatingLanguage"
)]
pub(crate) fn held(language: &AllocatingLanguage) -> bool {
    let _profiler = dhat::Profiler::builder().testing().build();
    let Ok(numbered) = NumberedWalk::new(*language, Off) else {
        return false;
    };
    let mut reader = numbered.open_typed();
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1_usize)));
    let prepared = store.prepare(&function_shape());
    let project = NoProject(ProjectSearchScope::Undeclared);
    let (mut read_tree, mut baseline_tree, mut symbols) =
        (FileTree::default(), FileTree::default(), Symbols::default());
    let needs = RelationNeeds(&[Relation::Function]);
    let request = WalkRequest {
        path: SourcePath::from("sample.double"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(SAMPLE),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Unwanted,
    };
    let mut consumer = PooledFunctionConsumer {
        store: &mut store,
        shape: &prepared,
        verify_rows: true,
        last_rows: 0_usize,
        last_accepted: false,
        last_diagnostics: 0_usize,
    };

    let warmed = measure_blocks(WARMUPS, || {
        let ok = reader
            .visit(
                request,
                needs,
                &[],
                &project,
                &mut read_tree,
                &mut symbols,
                &mut consumer,
            )
            .is_ok();
        ok && run_baseline(&mut baseline_tree, request.source)
    });
    if warmed.is_none() {
        return false;
    }
    assert_eq!(consumer.last_rows, 2_usize, "two function tokens written");
    assert!(consumer.last_accepted, "syntax acceptance recorded");
    assert_eq!(consumer.last_diagnostics, 1_usize, "metadata diagnostic");

    consumer.verify_rows = false;
    let Some(reading_blocks) = measure_blocks(ITERATIONS, || {
        reader
            .visit(
                request,
                needs,
                &[],
                &project,
                &mut read_tree,
                &mut symbols,
                &mut consumer,
            )
            .is_ok()
    }) else {
        return false;
    };
    let Some(parser_blocks) = measure_blocks(ITERATIONS, || {
        run_baseline(&mut baseline_tree, request.source)
    }) else {
        return false;
    };
    reading_blocks <= parser_blocks
}
