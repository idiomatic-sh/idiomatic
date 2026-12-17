//! DHAT allocation comparison proving `NumberedWalk` reading allocates no more blocks than its parser library (`tests.tsv:50`).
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
use ryo_relations::catalog::schema::{Function, FunctionRow};
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{Count, NameText, Offset, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, EmbeddedMapping, EmbeddedText, KindBits,
    SyntaxAcceptance, TreeImpact,
};
use ryo_tree::tree_read::types::{FieldCode, FileColumns, FileSummary};
use ryo_tree::trees::interface::TreesServicePort as _;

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
struct AllocatingLanguage {
    /// Whether the reader allocates a heap block for every element it visits.
    greedy_reader: bool,
}

/// Per-file state lent to `Function` filling during one walk.
struct AllocatingFile<'f> {
    /// Finished file tree lent for this file.
    tree: &'f FileColumns,
    /// File identifier being walked.
    file: FileId,
    /// Whether to allocate per element while filling `function`.
    greedy: bool,
}

/// Filler item for `function`: allocates nothing when quiet and one block per element when greedy.
struct FunctionFiller<I> {
    /// Recorder used by the generated fill implementation.
    instruments: I,
}

ryo_language::fills! {
    FunctionFiller<I> => Function, file<'f>(<AllocatingLanguage as Fillers>::File<'f>) |file, _words, rows| {
        for index in 0..usize::from(FileSummary::from(file.tree).elements) {
            if file.greedy { drop(std::hint::black_box(Box::new(0_u8))); }
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            if ryo_tree::tree_read::types::Element::from((file.tree,at)).kind == KindBits::from(KIND_TOKEN) {
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: Symbol::from(1_u32),
                    file: file.file,
                    span: ryo_tree::tree_read::types::Element::from((file.tree,at)).span,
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
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = AllocatingFile<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_function);

    fn named<Sink>() -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    compact_methods! {
        fn function(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::filled(&FunctionFiller { instruments: Off }, file, words, demand, rows)
        }
        fn completeness(_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if relation == Relation::Function { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn notes() -> ryo_language::connection::concepts::fillers::interface::FileNotes<Self> {
            ryo_language::connection::concepts::fillers::interface::FileNotes::Absent
        }
        fn spells(&self, kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_TOKEN) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary(&self) -> WalkVocabulary {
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
fn write_token(tree: &mut impl TreeRead, kind: u16, start: u32, end: u32) {
    tree.token(
        KindBits::from(kind),
        FieldCode::NO_FIELD,
        Offset::from(start),
        Offset::from(end),
    );
}

/// Runs the library parse traversal over `bytes` into `tree`, allocating one library scratch buffer per file.
fn library_parse(bytes: ByteSlice<'_>, tree: &mut impl TreeRead) {
    let raw = <&[u8]>::from(bytes);
    let scratch = Vec::<u8>::with_capacity(raw.len() + 64_usize);
    drop(std::hint::black_box(scratch));

    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let zero = Offset::from(0_u32);
    tree.enter_node(KindBits::from(KIND_ROOT), FieldCode::NO_FIELD, zero);
    tree.enter_implied_node(KindBits::from(KIND_IMPLIED), FieldCode::NO_FIELD);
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
    tree.enter_node(KindBits::from(KIND_EMBEDDED), FieldCode::NO_FIELD, zero);
    write_token(tree, KIND_EMBEDDED, 0_u32, 3_u32);
    tree.leave_node(Offset::from(3_u32));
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

impl WalkProviderServicePort for AllocatingLanguage {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = ();
    const KIND_COUNT: Count = Count(5_usize);

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"allocating-double-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<AllocatingLanguage>> WalkUseCase
    for WalkUseCaseImpl<(&AllocatingLanguage, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, (), visit) = &mut self.0;
        library_parse(request.source, *tree);
        let finished = tree.finished().as_ref();
        let mut state = AllocatingFile {
            tree: finished,
            file: request.file,
            greedy: provider.greedy_reader,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Consumer filling `Relation::Function` through the full production `write_filled -> fill -> filled -> bound -> read -> release` lifecycle.
struct PooledFunctionConsumer<'s, T>
where
    T: Tables,
{
    /// Worker store lending pooled column buffers.
    store: &'s mut T,
    /// Prepared 4-column shape of `Relation::Function`.
    shape: &'s T::Prepared,
    /// Number of rows filled on the most recent file.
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
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        self.last_accepted = FileSummary::from(file.tree).acceptance == SyntaxAcceptance::Accepted;
        self.last_diagnostics = usize::from(FileSummary::from(file.tree).errors);
        let mut writer = self.store.write_filled(self.shape);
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
        let slot = writer.filled().expect("validated fill");
        let table = self.store.bound(&slot);
        let reader = self.store.read(&table);
        let rows = usize::from(reader.rows());
        assert_eq!(rows, 2_usize, "two function tokens written");
        let _first = reader
            .column(ColumnNumber::from(0_u32))
            .at(RowNumber::from(0_u32));
        self.last_rows = rows;
        drop(slot);
        self.store.release(table);
    }
}

/// Runs `step` `count` times, returning total DHAT heap blocks allocated or `None` on failure.
fn measure_blocks(count: usize, mut step: impl FnMut() -> bool) -> Option<u64> {
    let before = crate::blocks();
    for _ in 0..count {
        if !step() {
            return None;
        }
    }
    Some(crate::blocks() - before)
}

/// Runs the parser-only baseline over `source` into `tree`.
fn run_baseline(tree: &mut impl TreeRead, source: ByteSlice<'_>) -> bool {
    let writer = tree.writer(AllocatingLanguage::KIND_COUNT);
    library_parse(source, writer);
    let finished = writer.finished();
    let accepted = finished.acceptance_of();
    assert_eq!(accepted, SyntaxAcceptance::Accepted, "baseline acceptance");
    true
}

/// Runs the allocation row over `language` and returns whether reading allocates no more blocks than the library parse.
fn held(language: AllocatingLanguage) -> bool {
    let Ok(numbered) = NumberedWalk::try_from((
        move || language,
        crate::fixture_symbols::new(Off),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::fixture_trees::new(Off),
    )) else {
        return false;
    };
    let mut reader = numbered.open_typed();
    let mut store = store_table::open_worker(Off);
    let prepared = store.prepare(&crate::catalog_shape(Relation::Function));
    let (mut baseline_tree, mut symbols) =
        (crate::fixture_trees::new(Off).empty(), Symbols::default());
    let request = WalkRequest {
        path: SourcePath::from("sample.double"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(SAMPLE),
        fields: FieldRequest::Unwanted,
    };
    let mut consumer = PooledFunctionConsumer {
        store: &mut store,
        shape: &prepared,
        last_rows: 0_usize,
        last_accepted: false,
        last_diagnostics: 0_usize,
    };

    let visit = VisitRequest {
        request,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let warmed = measure_blocks(WARMUPS, || {
        let ok = reader.visit(visit, &mut symbols, &mut consumer).is_ok();
        ok && run_baseline(&mut baseline_tree, request.source)
    });
    if warmed.is_none() {
        return false;
    }
    assert_eq!(consumer.last_rows, 2_usize, "two function tokens written");
    assert!(consumer.last_accepted, "syntax acceptance recorded");
    assert_eq!(consumer.last_diagnostics, 1_usize, "metadata diagnostic");

    let live_before = crate::live_bytes();
    let Some(reading_blocks) = measure_blocks(ITERATIONS, || {
        reader.visit(visit, &mut symbols, &mut consumer).is_ok()
    }) else {
        return false;
    };
    let live_after = crate::live_bytes();
    assert_eq!(
        live_after, live_before,
        "warmed language reading must not retain heap across iterations"
    );
    let Some(parser_blocks) = measure_blocks(ITERATIONS, || {
        run_baseline(&mut baseline_tree, request.source)
    }) else {
        return false;
    };
    reading_blocks <= parser_blocks
}

ryo_replay::allocation_cases! {
    fn reading_allocates_as_the_parser_library_does() {
        measure_language();
    }
}

/// Check both the baseline reader and a deliberately allocating reader.
fn measure_language() {
    let baseline = Profiler::builder().testing().build();
    let library_only = held(AllocatingLanguage {
        greedy_reader: false,
    });
    drop(baseline);

    let control = Profiler::builder().testing().build();
    let extra_allocation = held(AllocatingLanguage {
        greedy_reader: true,
    });
    drop(control);

    assert!(
        library_only && !extra_allocation,
        "expected library-only reads to meet the budget ({library_only}) and a reader allocating per element to exceed it ({extra_allocation})"
    );
}
