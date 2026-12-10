//! DHAT heap allocation suite proving pooled column reuse across whole, keyed, and repeated-partial fills (`tests.tsv:51`).

use crate::catalog_shape;
use crate::store_table::open_worker;
use crate::subject::walk::interface::WalkUseCase;
use crate::subject::{
    AbsenceCause, ByteSlice, Bytes, CellWord, Cells as _, CellsService, Column, ColumnNumber,
    ColumnRead as _, Connection as _, ConnectionService, Count, Coverage, Demand, Dictionary,
    ElementForm, Expansions, FactAnswer, FactSource, FieldNames, FieldRequest, FileCompleteness,
    FileFacts, FileId, FilePath, FileProject, FileRelation, FileRows, FileTree, FileTreeWriter,
    FileVisit, Fill, FillCompleteness, FillExtent, Fillers, FixedNames, Function, FunctionRow,
    KindBits, LanguageNaming, Missing, NO_FIELD, NameText, NamedRequest, NodeId, NoteRequest,
    NumberedConsumer, NumberedFile, NumberedWalk, ObservedEntries, ObservedEntryState, Offset,
    OptionalCapability, ParseConfigurationIdentity, Position, ProjectSearchScope, ProjectUse,
    Recognition, Relation, RelationNeeds, RenderOutcome, RenderRequest, ReportText, RowNumber,
    Rows, SkippedDirectory, SourcePath, SourceWords, Symbol, Symbols, SyntaxCompleteness,
    TableFill, TextCarriage, TokenLink, TokenLinkColumn, TokenLinkRow, TreeRead as _,
    TreeWrite as _, TypedReader as _, UnknownName, VisitRequest, WalkError, WalkKinds, WalkRequest,
    WalkVocabulary,
};
use crate::{blocks, isolated, live_bytes};
use instrumentation::Off;
use ryo_table::{RowCount, StoredRead as _, TableColumns as _, Tables};
use std::path::Path;

/// Base file count `N` compared against `4N` files.
const BASE_FILES: usize = 8;
/// Number of repeated `partial` / `partial_at` calls issued after the first partial report.
const EXTRA_PARTIALS: usize = 16;
/// Grammar kind for the file root.
const KIND_ROOT: u16 = 1;
/// Grammar kind for each function token.
const KIND_FUNC: u16 = 2;

/// Local fixture language double filling whole `Function` and keyed `TokenLink` across files.
#[derive(Clone, Copy, Debug)]
struct PooledFillWalk;

/// Per-file state lent to `Function` and `TokenLink` filling.
struct PooledFillState<'f> {
    /// Finished file tree lent for this visit.
    tree: &'f FileTree,
    /// Identifier of the visited file.
    file: FileId,
    /// Extra `partial` / `partial_at` calls to emit after the first (`None` = complete).
    extra_partials: Option<usize>,
}

/// Whole-relation filler emitting one `FunctionRow` per `KIND_FUNC` token and optional partial reports.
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
        if let Some(extra) = file.extra_partials {
            rows.partial(ReportText::from("first partial report"), Missing::Any);
            let before = blocks();
            for step in 0..extra {
                if step % 2_usize == 0_usize {
                    rows.partial(ReportText::from("repeated partial"), Missing::Any);
                } else {
                    rows.partial_at(file.file, ReportText::from("repeated partial_at"), Missing::Any);
                }
            }
            assert_eq!(blocks() - before, 0_u64, "repeated partial calls must allocate zero heap blocks");
        }
    }
}

/// Writes one `TokenLinkRow` between adjacent token positions `src` and `dst`.
fn write_link(file: &PooledFillState<'_>, src: u32, dst: u32, rows: &mut impl Rows<TokenLinkRow>) {
    let (start_pos, end_pos) = (Position::from(src), Position::from(dst));
    rows.write(TokenLinkRow {
        source: CellsService.node_id(file.file, start_pos),
        target: CellsService.node_id(file.file, end_pos),
        link_kind: Symbol::from(1_u32),
        file: file.file,
        span: file.tree.span_of(start_pos),
    });
}

/// Keyed filler for `TokenLink` answering whole, source-keyed, and target-keyed demands.
struct PooledTokenLinkItem;

ryo_language::fills! {
    PooledTokenLinkItem => TokenLink, walk(PooledFillWalk) |file, _words, rows| {
        write_link(file, 1_u32, 2_u32, rows);
        write_link(file, 2_u32, 3_u32, rows);
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let at = u32::from(CellsService.node_position(NodeId::from(u64::from(key))));
        if at == 1_u32 || at == 2_u32 {
            write_link(file, at, at + 1_u32, rows);
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Target)) |file, _words, key, rows| {
        let at = u32::from(CellsService.node_position(NodeId::from(u64::from(key))));
        if at == 2_u32 || at == 3_u32 {
            write_link(file, at - 1_u32, at, rows);
        }
    }
}

macro_rules! all_but_pooled_entry {
    (function $row:ident) => {};
    (token_link $row:ident) => {};
    ($module:ident $row:ident) => { ryo_language::no_fillers!(@entry $module $row); };
}

macro_rules! all_but_pooled {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_pooled_entry!($module $row); )* )*
    };
}

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl Fillers for PooledFillWalk {
    type File<'f> = PooledFillState<'f>;
    ryo_language::each_relation!(all_but_pooled);

    compact_methods! {
        fn function(file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            ConnectionService.filled::<PooledFunctionItem>(file, words, demand, rows)
        }
        fn token_link(file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            ConnectionService.filled_keyed::<PooledTokenLinkItem>(file, words, demand, rows)
        }
        fn completeness(_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(relation: Relation) -> Coverage {
            if matches!(relation, Relation::Function | Relation::TokenLink) { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(file: &mut Self::File<'_>) -> FillCompleteness {
            if file.extra_partials.is_some() { FillCompleteness::Incomplete } else { FillCompleteness::Complete }
        }
        fn named(_: &mut Self::File<'_>, request: NamedRequest<'_, '_>, _: &mut [&mut dyn TableFill]) -> Vec<Result<FileRows, WalkError>> {
            request.relations.iter().map(|_| Err(WalkError::Unsupported)).collect()
        }
        fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
        fn render(_: &mut Self::File<'_>, _: RenderRequest<'_>, _: &mut Dictionary) -> Result<RenderOutcome, WalkError> {
            Ok(RenderOutcome::NotApplicable)
        }
        fn spells(kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_FUNC) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary() -> WalkVocabulary {
            WalkVocabulary {
                kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("root"), NameText::from("function")]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames(vec![NameText::from("fn")]),
            }
        }
    }
}

impl WalkUseCase for PooledFillWalk {
    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(3_usize.to_le_bytes());

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"pooled-fill-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
        fn walk(&self, request: WalkRequest<'_>, _needs: RelationNeeds<'_>, tree: &mut FileTreeWriter<'_>, _scratch: &mut Self::Scratch, visit: &mut impl FileVisit) -> Result<(), WalkError> {
            let end = Offset::from(u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX));
            tree.enter_node(KindBits::from(KIND_ROOT), NO_FIELD, Offset::from(0_u32));
            for (start, stop) in [(0_u32, 4_u32), (5_u32, 9_u32), (10_u32, 14_u32)] {
                tree.token(KindBits::from(KIND_FUNC), NO_FIELD, Offset::from(start), Offset::from(stop));
            }
            tree.leave_node(end);
            let finished = ryo_tree::tree_write::service::finished(tree);
            let extra_partials = match request.path.as_ref() {
                "partial_once.lang" => Some(0_usize),
                "partial_many.lang" => Some(EXTRA_PARTIALS),
                _ => None,
            };
            let mut state = PooledFillState { tree: finished, file: request.file, extra_partials };
            let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
            visit.visit(FileFacts { file: request.file, path: request.path, tree: finished, source: request.source, facts: &mut facts });
            Ok(())
        }
    }
}

/// No-op `FileProject` double for single-file pooled fill runs.
struct NoProject(ProjectSearchScope);
impl FileProject for NoProject {
    compact_methods! {
        fn entry(&self, _: &Path) -> ObservedEntryState { ObservedEntryState::Unknown }
        fn entries(&self, _: &[FilePath]) -> ObservedEntries { ObservedEntries::default() }
        fn search_scope(&self) -> &ProjectSearchScope { &self.0 }
    }
}

/// Fill mode measured by `MeasuringConsumer`.
#[derive(Clone, Copy)]
enum MeasureMode {
    /// Whole-relation `Relation::Function` fill under `Demand::Exists`.
    WholeFunction,
    /// Keyed `Relation::TokenLink` fill under `Demand::Key` on column 0 (`Source`).
    KeyedTokenLink,
    /// Partial `Relation::Function` fill verifying first-only partial report allocation.
    PartialFunction,
}

/// Consumer measuring DHAT heap blocks allocated inside `facts.fill` over a pooled `WorkerFiller`.
struct MeasuringConsumer<'s, T>
where
    T: Tables,
{
    /// Pooled worker store.
    store: &'s mut T,
    /// Prepared shapes `(Function, TokenLink)`.
    shapes: [&'s T::Prepared; 2],
    /// Active fill mode.
    mode: MeasureMode,
    /// File id of the file currently being visited.
    current_file: FileId,
    /// Cumulative blocks allocated during `facts.fill`.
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
        let (relation, shape, demand, expected_rows) = match self.mode {
            MeasureMode::WholeFunction | MeasureMode::PartialFunction => {
                (Relation::Function, self.shapes[0], Demand::Exists, 3_usize)
            }
            MeasureMode::KeyedTokenLink => {
                let key = CellWord::from(u64::from(
                    CellsService.node_id(self.current_file, Position::from(2_u32)),
                ));
                let demand = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key,
                };
                (Relation::TokenLink, self.shapes[1], demand, 1_usize)
            }
        };
        let mut filler = self.store.write_filled(shape);
        let before = blocks();
        let ans = file
            .facts
            .fill(relation, &demand, file.fact_words, &mut filler);
        self.fill_blocks += blocks() - before;
        match (self.mode, ans) {
            (MeasureMode::PartialFunction, FactAnswer::Partial(partial)) => {
                assert_eq!(partial.cause.as_ref(), "first partial report");
            }
            (
                MeasureMode::WholeFunction | MeasureMode::KeyedTokenLink,
                FactAnswer::Answered(FillExtent::Asked),
            ) => {}
            (_, other) => panic!("unexpected fill answer: {other:?}"),
        }
        let slot = self.store.filled(filler).expect("validated fill");
        let table = self.store.bound(&slot);
        let reader = self.store.read(&table);
        assert_eq!(reader.rows(), RowCount::from(expected_rows), "row count");
        let _id = reader
            .column(ColumnNumber::from(0_u32))
            .at(RowNumber::from(0_u32));
        self.verified_rows += usize::from(reader.rows());
        drop(slot);
        self.store.release(table);
    }
}

/// Runs a pooled-fill batch across N and 4N files, verifying zero column allocations and zero retained-heap growth.
fn assert_pooled_mode_bounds(
    run_batch: &mut impl FnMut(
        MeasureMode,
        &'static str,
        std::ops::RangeInclusive<usize>,
    ) -> (u64, usize),
    mode: MeasureMode,
    rows_per_file: usize,
    label: &str,
) {
    let quad_files = BASE_FILES * 4_usize;
    let _warmup = run_batch(mode, "warmup.lang", 0..=0);
    let live_before = live_bytes();
    let (base_blocks, base_rows) = run_batch(mode, "batch_n.lang", 1..=BASE_FILES);
    let live_after_base = live_bytes();
    let (quad_blocks, quad_rows) = run_batch(
        mode,
        "batch_4n.lang",
        (BASE_FILES + 1_usize)..=(BASE_FILES + quad_files),
    );
    let live_after_quad = live_bytes();
    assert_eq!(
        (base_rows, quad_rows),
        (BASE_FILES * rows_per_file, quad_files * rows_per_file),
        "{label} rows"
    );
    assert_eq!(
        (base_blocks, quad_blocks),
        (0_u64, 0_u64),
        "{label} allocates zero columns"
    );
    assert_eq!(
        live_after_base, live_before,
        "{label} retained heap must not grow across N={BASE_FILES} files"
    );
    assert_eq!(
        live_after_quad, live_after_base,
        "{label} retained heap must not grow across 4N={quad_files} files"
    );
    assert_eq!(
        base_blocks / u64::try_from(BASE_FILES).expect("N fits u64"),
        quad_blocks / u64::try_from(quad_files).expect("4N fits u64"),
        "{label} per-file allocation constant between N and 4N",
    );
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
    let (mut reader, mut store) = (numbered.open_typed(), open_worker(Off));
    let fn_shape = store.prepare(&catalog_shape(Relation::Function));
    let link_shape = store.prepare(&catalog_shape(Relation::TokenLink));
    let project = NoProject(ProjectSearchScope::Undeclared);
    let (mut tree, mut symbols) = (FileTree::default(), Symbols::default());
    let needs = RelationNeeds(&[Relation::Function, Relation::TokenLink]);
    let source = ByteSlice::from(&b"fn_a fn_b fn_c"[..]);
    let mut consumer = MeasuringConsumer {
        store: &mut store,
        shapes: [&fn_shape, &link_shape],
        mode: MeasureMode::WholeFunction,
        current_file: FileId::from(0_u32),
        fill_blocks: 0_u64,
        verified_rows: 0_usize,
    };

    let mut run_batch =
        |mode: MeasureMode, path: &'static str, range: std::ops::RangeInclusive<usize>| {
            consumer.mode = mode;
            consumer.fill_blocks = 0_u64;
            consumer.verified_rows = 0_usize;
            for index in range {
                let file = FileId::from(u32::try_from(index).expect("file id fits u32"));
                let req = WalkRequest {
                    path: SourcePath::from(path),
                    file,
                    source,
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    fields: FieldRequest::Unwanted,
                };
                consumer.current_file = file;
                reader
                    .visit(
                        VisitRequest {
                            request: req,
                            needs,
                            named: &[],
                            project: &project,
                        },
                        &mut tree,
                        &mut symbols,
                        &mut consumer,
                    )
                    .expect("visit ok");
            }
            (consumer.fill_blocks, consumer.verified_rows)
        };

    for (mode, rows_per_file, label) in [
        (MeasureMode::WholeFunction, 3_usize, "whole Function"),
        (MeasureMode::KeyedTokenLink, 1_usize, "keyed TokenLink"),
    ] {
        assert_pooled_mode_bounds(&mut run_batch, mode, rows_per_file, label);
    }

    // M3: repeated `partial` / `partial_at` calls after the first partial report allocate zero heap blocks.
    let (once_blocks, once_rows) =
        run_batch(MeasureMode::PartialFunction, "partial_once.lang", 100..=100);
    let (many_blocks, many_rows) =
        run_batch(MeasureMode::PartialFunction, "partial_many.lang", 101..=101);
    assert_eq!(
        (once_rows, many_rows),
        (3_usize, 3_usize),
        "partial fills preserve rows"
    );
    assert_eq!(
        once_blocks, many_blocks,
        "repeated partial calls allocate zero extra blocks"
    );
}
