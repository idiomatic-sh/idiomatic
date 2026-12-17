//! DHAT heap allocation suite proving pooled column reuse across whole, keyed, and repeated-partial fills (`tests.tsv:51`).
use crate::author_fixture;
use crate::store_table;
use crate::subject::CellsService;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{ByteSlice, FixedNames, SourcePath, SyntaxCompleteness};
use crate::subject::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::subject::connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
use crate::subject::connection::concepts::file_visit::types::ParsedFile;
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::subject::connection::concepts::source_words::types::SourceWords;
use crate::subject::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as _,
};
use crate::subject::connection::concepts::typed_reader::types::NumberedFile;
use crate::subject::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::subject::connection::errors::WalkError;
use crate::subject::connection::types::{
    Coverage, FactAnswer, FieldRequest, FileCompleteness, FileRelation, Fill, FillCompleteness,
    FillExtent, LanguageNaming, NoteRequest, ProjectUse, Recognition, VisitRequest, WalkRequest,
    WordRequest,
};
use crate::subject::walk::concepts::numbered::schema::NumberedWalk;
use crate::subject::walk::interface::{WalkProviderServicePort, WalkUseCase};
use dhat::Profiler;
use instrumentation::Off;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_operators::prepare::types::Demand;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::schema::{
    Function, FunctionRow, TokenLink, TokenLinkColumn, TokenLinkRow,
};
use ryo_relations::catalog::types::{Column, Expansions, OptionalCapability, Relation};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::{CellWord, Count, NameText, Offset, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::{Element, FieldCode, FileColumns};
use std::ops::RangeInclusive;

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
    tree: &'f FileColumns,
    /// Identifier of the visited file.
    file: FileId,
    /// Extra `partial` / `partial_at` calls to emit after the first (`None` = complete).
    extra_partials: Option<usize>,
}

/// Whole-relation filler emitting one `FunctionRow` per `KIND_FUNC` token and optional partial reports.
struct PooledFunctionItem<I> {
    /// Recorder used by the generated fill implementation.
    instruments: I,
}

ryo_language::fills! {
    PooledFunctionItem<I> => Function, file<'f>(<PooledFillWalk as Fillers>::File<'f>) |file, _words, rows| {
        for index in 0..usize::from(ryo_tree::tree_read::types::FileSummary::from(file.tree).elements) {
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            if Element::from((file.tree,at)).kind == KindBits::from(KIND_FUNC)
            {
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: Symbol::from(1_u32),
                    file: file.file,
                    span: Element::from((file.tree,at)).span,
                });
            }
        }
        if let Some(extra) = file.extra_partials {
            rows.partial(ReportText::from("first partial report"), Missing::Any);
            let before = crate::blocks();
            for step in 0..extra {
                if step % 2_usize == 0_usize {
                    rows.partial(ReportText::from("repeated partial"), Missing::Any);
                } else {
                    rows.partial_at(file.file, ReportText::from("repeated partial_at"), Missing::Any);
                }
            }
            assert_eq!(crate::blocks() - before, 0_u64, "repeated partial calls must allocate zero heap blocks");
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
        span: Element::from((file.tree, start_pos)).span,
    });
}

/// Keyed filler for `TokenLink` answering whole, source-keyed, and target-keyed demands.
struct PooledTokenLinkItem<I> {
    /// Recorder used by the generated fill implementation.
    instruments: I,
}

ryo_language::fills! {
    PooledTokenLinkItem<I> => TokenLink, file<'f>(<PooledFillWalk as Fillers>::File<'f>) |file, _words, rows| {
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

/// Emit an absent filler for a relation unless this fixture serves it.
macro_rules! all_but_pooled_entry {
    (function $row:ident) => {};
    (token_link $row:ident) => {};
    ($module:ident $row:ident) => { ryo_language::no_fillers!(@entry $module $row); };
}

/// Apply the pooled fixture’s exclusions to the complete relation catalog.
macro_rules! all_but_pooled {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_pooled_entry!($module $row); )* )*
    };
}

/// Expand the fixture’s compact method declarations into ordinary trait methods.
macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl Fillers for PooledFillWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = PooledFillState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_pooled);

    fn named<Sink>() -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    compact_methods! {
        fn function(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::filled(&PooledFunctionItem { instruments: Off }, file, words, demand, rows)
        }
        fn token_link(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<TokenLinkRow>) -> Fill {
            ryo_language::connection::concepts::keyed_fill_dispatch::interface::KeyedFillDispatchServicePort::filled_keyed(&PooledTokenLinkItem { instruments: Off }, file, words, demand, rows)
        }
        fn completeness(_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if matches!(relation, Relation::Function | Relation::TokenLink) { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
            if file.extra_partials.is_some() { FillCompleteness::Incomplete } else { FillCompleteness::Complete }
        }
        fn notes() -> ryo_language::connection::concepts::fillers::interface::FileNotes<Self> {
            ryo_language::connection::concepts::fillers::interface::FileNotes::Absent
        }
        fn spells(&self, kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_FUNC) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("root"), NameText::from("function")]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames(vec![NameText::from("fn")]),
            }
        }
    }
}

/// Scoped fixture binding for one provider, writer, scratch buffer and visitor.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies borrowed for this operation.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

impl WalkProviderServicePort for PooledFillWalk {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = ();
    const KIND_COUNT: Count = Count(3_usize);

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"pooled-fill-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<PooledFillWalk>> WalkUseCase
    for WalkUseCaseImpl<(&PooledFillWalk, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, (), visit) = &mut self.0;
        let end =
            Offset::from(u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        for (start, stop) in [(0_u32, 4_u32), (5_u32, 9_u32), (10_u32, 14_u32)] {
            tree.token(
                KindBits::from(KIND_FUNC),
                FieldCode::NO_FIELD,
                Offset::from(start),
                Offset::from(stop),
            );
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let extra_partials = match request.path.as_ref() {
            "partial_once.lang" => Some(0_usize),
            "partial_many.lang" => Some(EXTRA_PARTIALS),
            _ => None,
        };
        let mut state = PooledFillState {
            tree: finished,
            file: request.file,
            extra_partials,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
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
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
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
        let before = crate::blocks();
        let ans = file
            .facts
            .fill(relation, &demand, file.fact_words, &mut filler);
        self.fill_blocks += crate::blocks() - before;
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
        let slot = filler.filled().expect("validated fill");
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
    run_batch: &mut impl FnMut(MeasureMode, &'static str, RangeInclusive<usize>) -> (u64, usize),
    mode: MeasureMode,
    rows_per_file: usize,
    label: &str,
) {
    let quad_files = BASE_FILES * 4_usize;
    let _warmup = run_batch(mode, "warmup.lang", 0..=0);
    let live_before = crate::live_bytes();
    let (base_blocks, base_rows) = run_batch(mode, "batch_n.lang", 1..=BASE_FILES);
    let live_after_base = crate::live_bytes();
    let (quad_blocks, quad_rows) = run_batch(
        mode,
        "batch_4n.lang",
        (BASE_FILES + 1_usize)..=(BASE_FILES + quad_files),
    );
    let live_after_quad = crate::live_bytes();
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

ryo_replay::allocation_cases! {
    fn a_second_files_fill_allocates_no_column() {
        measure_fill();
    }
}

/// Measure retained bytes and column allocations across pooled fills.
fn measure_fill() {
    let _profiler = Profiler::builder().testing().build();

    let numbered = NumberedWalk::try_from((
        || PooledFillWalk,
        crate::fixture_symbols::new(Off),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::fixture_trees::new(Off),
    ))
    .expect("pooled fill walk links");
    let (mut reader, mut store) = (numbered.open_typed(), store_table::open_worker(Off));
    let fn_shape = store.prepare(&crate::catalog_shape(Relation::Function));
    let link_shape = store.prepare(&crate::catalog_shape(Relation::TokenLink));
    let mut symbols = Symbols::default();
    let source = ByteSlice::from(&b"fn_a fn_b fn_c"[..]);
    let mut consumer = MeasuringConsumer {
        store: &mut store,
        shapes: [&fn_shape, &link_shape],
        mode: MeasureMode::WholeFunction,
        current_file: FileId::from(0_u32),
        fill_blocks: 0_u64,
        verified_rows: 0_usize,
    };

    let mut run_batch = |mode: MeasureMode, path: &'static str, range: RangeInclusive<usize>| {
        consumer.mode = mode;
        consumer.fill_blocks = 0_u64;
        consumer.verified_rows = 0_usize;
        for index in range {
            let file = FileId::from(u32::try_from(index).expect("file id fits u32"));
            let req = WalkRequest {
                path: SourcePath::from(path),
                file,
                source,
                fields: FieldRequest::Unwanted,
            };
            consumer.current_file = file;
            reader
                .visit(
                    VisitRequest {
                        request: req,
                        naming: LanguageNaming::Detected,
                        notes: NoteRequest::Unwanted,
                        words: WordRequest::Unwanted,
                    },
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
