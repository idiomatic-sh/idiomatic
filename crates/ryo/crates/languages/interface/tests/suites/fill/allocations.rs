//! DHAT heap allocation suite proving pooled column reuse across files (`tests.tsv:51`).

use crate::store_table::{catalog_shape, open_worker};
use crate::subject::walk::interface::WalkUseCase;
use crate::subject::{
    AbsenceCause, ByteSlice, Bytes, Cells as _, CellsService, ColumnNumber, ColumnRead as _,
    Connection as _, ConnectionService, Count, Coverage, Demand, Dictionary, ElementForm,
    Expansions, FLOAT_TEXT_BYTES, FactAnswer, FactSource, FieldNames, FieldRequest,
    FileCompleteness, FileFacts, FileId, FilePath, FileProject, FileRelation, FileRows, FileTree,
    FileTreeWriter, FileVisit, Fill, FillCompleteness, FillExtent, Fillers, FixedNames, Function,
    FunctionRow, KindBits, LanguageNaming, NO_FIELD, NameText, NamedRequest, NoteRequest,
    NumberedConsumer, NumberedFile, NumberedWalk, ObservedEntries, ObservedEntryState, Off, Offset,
    OptionalCapability, ParseConfigurationIdentity, Position, ProjectSearchScope, ProjectUse,
    Recognition, Relation, RelationNeeds, RenderOutcome, RenderRequest, RowNumber, Rows,
    SkippedDirectory, SourcePath, SourceWords, Symbol, Symbols, SyntaxCompleteness, TableFill,
    TextCarriage, TreeRead as _, TreeWrite as _, TypedReader as _, UnknownName, WalkError,
    WalkKinds, WalkRequest, WalkVocabulary,
};
use crate::{blocks, isolated};
use ryo_table::{RowCount, StoredRead as _, TableColumns as _, Tables};
use std::path::Path;

/// Base file count `N` compared against `4N` files.
const BASE_FILES: usize = 8;
/// Grammar kind for the file root.
const KIND_ROOT: u16 = 1;
/// Grammar kind for each function token.
const KIND_FUNC: u16 = 2;

/// Local fixture language double filling `Relation::Function` across files.
#[derive(Clone, Copy, Debug)]
struct PooledFillWalk;

/// Per-file state lent to `Function` filling.
struct PooledFillState<'f> {
    /// Finished file tree lent for this visit.
    tree: &'f FileTree,
    /// Identifier of the visited file.
    file: FileId,
}

/// Whole-relation filler emitting one `FunctionRow` per `KIND_FUNC` token.
struct PooledFunctionItem;

ryo_language::fills! {
    PooledFunctionItem => Function, walk(PooledFillWalk) |file, _words, rows| {
        for index in 0..usize::from(file.tree.element_count()) {
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            if file.tree.form_of(at) == ElementForm::Token
                && file.tree.kind_of(at) == KindBits::from(KIND_FUNC)
            {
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

macro_rules! all_but_function_item {
    (function $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { ryo_language::no_filler!($module $($rest)*); };
}

macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(all_but_function_item, $module); )* )*
    };
}

macro_rules! stub_methods {
    ($(fn $name:ident(&self $(, $arg:ty)*) -> $ret:ty { $body:expr })*) => {
        $(fn $name(&self $(, _: $arg)*) -> $ret { $body })*
    };
}

impl Fillers for PooledFillWalk {
    type File<'f> = PooledFillState<'f>;
    ryo_language::each_relation!(all_but_function);

    fn function(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ConnectionService.filled::<PooledFunctionItem>(file, words, demand, rows)
    }
    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::Function {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }
    fn fills_are_complete(_: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        _: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }
    fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        _: &mut Self::File<'_>,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
    fn spells(kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(KIND_FUNC) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
            ]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(vec![NameText::from("fn")]),
        }
    }
}

impl WalkUseCase for PooledFillWalk {
    type Scratch = ();
    const KIND_COUNT: Count = FLOAT_TEXT_BYTES;

    stub_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"pooled-fill-v1") }
        fn includes_expansions(&self, Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, SourcePath<'_>, LanguageNaming) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let end =
            Offset::from(u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX));
        tree.enter_node(KindBits::from(KIND_ROOT), NO_FIELD, Offset::from(0_u32));
        for (start, stop) in [(0_u32, 4_u32), (5_u32, 9_u32), (10_u32, 14_u32)] {
            tree.token(
                KindBits::from(KIND_FUNC),
                NO_FIELD,
                Offset::from(start),
                Offset::from(stop),
            );
        }
        tree.leave_node(end);
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = PooledFillState {
            tree: finished,
            file: request.file,
        };
        let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
        visit.visit(FileFacts {
            file: request.file,
            path: request.path,
            tree: finished,
            source: request.source,
            facts: &mut facts,
        });
        Ok(())
    }
}

/// No-op `FileProject` double for single-file pooled fill runs.
struct NoProject(ProjectSearchScope);
impl FileProject for NoProject {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

/// Consumer measuring DHAT heap blocks allocated inside `facts.fill` over a pooled `WorkerFiller`.
struct MeasuringConsumer<'s, T>
where
    T: Tables,
{
    /// Pooled worker store providing `write_filled`, `filled`, `bound`, and `release`.
    store: &'s mut T,
    /// Prepared shape whose spare column pool is recycled across files.
    shape: &'s T::Prepared,
    /// Cumulative blocks allocated during `facts.fill` calls.
    fill_blocks: u64,
    /// Cumulative rows verified via borrowed column reads.
    verified_rows: usize,
}

impl<T> NumberedConsumer for MeasuringConsumer<'_, T>
where
    T: Tables,
{
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, _symbols: &mut Symbols)
    where
        F: FactSource,
    {
        let mut filler = self.store.write_filled(self.shape);
        let before = blocks();
        let answer = file.facts.fill(
            Relation::Function,
            &Demand::Exists,
            file.fact_words,
            &mut filler,
        );
        let after = blocks();
        self.fill_blocks += after - before;
        assert_eq!(
            answer,
            FactAnswer::Answered(FillExtent::Asked),
            "fill writes all rows"
        );

        let slot = self.store.filled(filler).expect("validated function fill");
        let table = self.store.bound(&slot);
        let reader = self.store.read(&table);
        assert_eq!(
            reader.rows(),
            RowCount::from(3_usize),
            "three function rows filled"
        );
        let _first_id = reader
            .column(ColumnNumber::from(0_u32))
            .at(RowNumber::from(0_u32));
        self.verified_rows += usize::from(reader.rows());
        drop(slot);
        self.store.release(table);
    }
}

/// Builds a minimal `WalkRequest` for `path`, `file`, and `source`.
fn walk_request<'a>(path: &'a str, file: usize, source: ByteSlice<'a>) -> WalkRequest<'a> {
    WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(u32::try_from(file).expect("file id fits u32")),
        source,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Unwanted,
    }
}

#[test]
fn a_second_files_fill_allocates_no_column() {
    if !isolated(concat!(
        module_path!(),
        "::a_second_files_fill_allocates_no_column"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let numbered = NumberedWalk::new(PooledFillWalk, Off).expect("pooled fill walk links");
    let mut reader = numbered.open_typed();
    let mut store = open_worker(Off);
    let prepared = store.prepare(&catalog_shape(Relation::Function));
    let project = NoProject(ProjectSearchScope::Undeclared);
    let (mut tree, mut symbols) = (FileTree::default(), Symbols::default());
    let needs = RelationNeeds(&[Relation::Function]);
    let source = ByteSlice::from(&b"fn_a fn_b fn_c"[..]);
    let mut consumer = MeasuringConsumer {
        store: &mut store,
        shape: &prepared,
        fill_blocks: 0_u64,
        verified_rows: 0_usize,
    };

    let mut run_batch =
        |path: &'static str, range: std::ops::RangeInclusive<usize>, label: &str| {
            consumer.fill_blocks = 0_u64;
            consumer.verified_rows = 0_usize;
            for index in range {
                reader
                    .visit(
                        walk_request(path, index, source),
                        needs,
                        &[],
                        &project,
                        &mut tree,
                        &mut symbols,
                        &mut consumer,
                    )
                    .expect(label);
            }
            (consumer.fill_blocks, consumer.verified_rows)
        };

    // First file warms the pooled TableFill spare buffers in `prepared`.
    let _warmup = run_batch("file_0.lang", 0..=0, "warmup file visit succeeds");

    // Measure N files: every subsequent fill reuses pooled column buffers and allocates zero columns.
    let (base_blocks, base_rows) = run_batch(
        "batch_n.lang",
        1..=BASE_FILES,
        "N-batch file visit succeeds",
    );
    assert_eq!(base_rows, BASE_FILES * 3_usize, "all N files filled 3 rows");
    assert_eq!(
        base_blocks, 0_u64,
        "subsequent fills over N={BASE_FILES} files must allocate zero column buffers, got {base_blocks}",
    );

    // Measure 4N files: per-file allocations remain 0 and constant between N and 4N.
    let quad_files = BASE_FILES * 4_usize;
    let (quad_blocks, quad_rows) = run_batch(
        "batch_4n.lang",
        (BASE_FILES + 1_usize)..=(BASE_FILES + quad_files),
        "4N-batch file visit succeeds",
    );
    assert_eq!(
        quad_rows,
        quad_files * 3_usize,
        "all 4N files filled 3 rows"
    );
    assert_eq!(
        quad_blocks, 0_u64,
        "subsequent fills over 4N={quad_files} files must allocate zero column buffers, got {quad_blocks}",
    );
    assert_eq!(
        base_blocks / u64::try_from(BASE_FILES).expect("N fits u64"),
        quad_blocks / u64::try_from(quad_files).expect("4N fits u64"),
        "per-file fill allocation must stay constant between N and 4N",
    );
}
