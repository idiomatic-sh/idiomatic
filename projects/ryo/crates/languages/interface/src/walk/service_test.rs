//! Unit tests for `WalkServicePort`, `NumberedWalk` single-parse visits, `LanguageRegistration`, and `link!`.

mod registration;

use crate::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, FixedNames, ManifestName, PrimaryFileRole, SourcePath};
use crate::author::types::{EntryObservation, ObservedEntries};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort,
};
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::interface::NamedFills;
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::manifest::interface::{ManifestReader, ManifestServicePort};
use crate::connection::concepts::manifest::types::{ProjectRequest, Resolved, Support};
use crate::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort,
};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::LanguageBuild;
use crate::connection::types::{
    Coverage, FactAnswer, FieldRequest, FileCompleteness, FileRelation, Fill, FillCompleteness,
    FillDemand, FillExtent, LanguageNaming, NoteRequest, ProjectUse, Recognition, VisitRequest,
    WalkRequest, WordRequest,
};
use crate::connection::types_test::test_tables;
use crate::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use crate::project::concepts::provider::types::NoPerFileReader;
use crate::walk::concepts::language::interface::LanguageServicePort;
use crate::walk::concepts::numbered::service_test::{self as worker_fixture, Bound};
use crate::walk::concepts::registrar::interface::RegistrarServicePort;
use crate::walk::concepts::syntax_read::interface::ReadServicePort;
use crate::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkServicePort as ParsedWalkServicePort;
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use crate::walk::constants::NO_CONFIGURATION;

use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_relations::rows::types::{Demand, TextCarriage};

use ryo_relations::catalog::schema::SyntaxErrorRow;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count, NameText, Offset, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::{DiagnosticRows as FileDiagnostics, FieldCode, FileColumns};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

struct NativeExtension(&'static str);

impl LanguageServicePort for NativeExtension {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(self.0) {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

struct CountingWalk<I: Instruments, D> {
    diagnostics: D,
    language: NativeExtension,
    parses: Arc<AtomicUsize>,
    recorder: I,
}

struct CountingState<'f> {
    tree: &'f FileColumns,
    file: FileId,
}

macro_rules! no_filler_unless_syntax_error {
    (syntax_error $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { $crate::no_filler!($module $($rest)*); };
}

macro_rules! no_fillers_except_syntax_error_group {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(no_filler_unless_syntax_error, $module); )* )*
    };
}

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl<I: Instruments, D: DiagnosticsServicePort + Clone + Send + Sync + 'static> Fillers
    for CountingWalk<I, D>
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.recorder
    }
    type File<'f> = CountingState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(no_fillers_except_syntax_error_group);

    fn syntax_error(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) -> Fill {
        for row in
            self.diagnostics
                .syntax_error_rows(FileDiagnostics::from(file.tree), file.file, words)
        {
            rows.write(row);
        }
        Fill::Written(match demand {
            Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
            Demand::Key { .. } => FillExtent::Whole,
        })
    }
    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    compact_methods! {
        fn completeness(&self,_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if relation == Relation::SyntaxError { Coverage::Answers }
            else if relation == Relation::Scope { Coverage::Absent(AbsenceCause::NotYetRead) }
            else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(&self,_: &Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(&self) -> crate::connection::concepts::fillers::interface::FileNotes<Self> {
            crate::connection::concepts::fillers::interface::FileNotes::FromFile(|_, _, out| {
            out.as_mut().extend_from_slice(b"note");
        })
        }
        fn spells(&self, kind: KindBits) -> TextCarriage {
            if u16::from(kind) == 2_u16 { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                node_kinds: 0_usize.into(),
                kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("root"), NameText::from("word")]),
                fields: FieldNames(vec![NameText::from(""), NameText::from("item")]),
                fixed: FixedNames(vec![NameText::from("fixed-one")]),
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

impl<I: Instruments, D: DiagnosticsServicePort + Clone + Send + Sync + 'static>
    WalkProviderServicePort for CountingWalk<I, D>
{
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut Tree,
        &'a mut <Self as WalkProviderServicePort>::Scratch,
        &'a mut V,
    )>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        SyntaxOutboundPort::scratch(self)
    }
    const KIND_COUNT: Count = Count(3_usize);

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { NO_CONFIGURATION }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, path: SourcePath<'_>) -> Recognition { self.language.recognizes(path) }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
            for (_, slot) in texts.iter().zip(out) {
                *slot = WordForm::NotIdentifier;
            }
        }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }
}

impl<I: Instruments, D: DiagnosticsServicePort + Clone + Send + Sync + 'static>
    SyntaxOutboundPort<I> for CountingWalk<I, D>
{
    type Scratch = EmptyScratchReader;
    fn scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type Reader<'a, Tree: TreeRead> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut EmptyScratchReader)>;
}

impl<Tree: TreeRead, I: Instruments, D: DiagnosticsServicePort + Clone + Send + Sync + 'static>
    ReadServicePort for WalkUseCaseImpl<(&CountingWalk<I, D>, &mut Tree, &mut EmptyScratchReader)>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, _) = &mut self.0;
        let _prev = provider.parses.fetch_add(1_usize, Ordering::SeqCst);
        let len =
            Offset::from(u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(1_u16),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut start = 0_usize;
        for word in <&[u8]>::from(request.source).split(|byte| *byte == b' ') {
            let end = start + word.len();
            if !word.is_empty() {
                tree.token(
                    KindBits::from(2_u16),
                    FieldCode::NO_FIELD,
                    Offset::from(u32::try_from(start).expect("fixture token start")),
                    Offset::from(u32::try_from(end).expect("fixture token end")),
                );
            }
            start = end + 1;
        }
        tree.diagnose(Offset::from(0_u32), len, NameText::from("sample"));
        tree.leave_node(len);
        Ok(())
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    D: DiagnosticsServicePort + Clone + Send + Sync + 'static,
    V: ParsedVisitServicePort<CountingWalk<I, D>>,
> ParsedWalkServicePort
    for WalkUseCaseImpl<(
        &CountingWalk<I, D>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, scratch, visit) = &mut self.0;
        <CountingWalk<I, D> as SyntaxOutboundPort<I>>::Reader::from((
            *provider,
            &mut **tree,
            &mut **scratch,
        ))
        .read(&request)?;
        let finished = tree.finished().as_ref();
        let mut state = CountingState {
            tree: finished,
            file: request.file,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

struct StubProjectUseCase;

macro_rules! absent_unit_readers {
    ($($method:ident => $relation:path),* $(,)?) => {
        $(fn $method<Worker>(&self) -> Support<ManifestReader<$relation, (), Worker>> where Worker: ManifestServicePort {
            Support::from(AbsenceCause::NoManifests)
        })*
    };
}

impl ProjectUseCase for StubProjectUseCase {
    type Derived = ();
    type PerFile = NoPerFileReader;
    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    compact_methods! {
        fn per_file(&self) -> crate::project::concepts::provider::interface::PerFileHandle<'_, Self::PerFile> { crate::project::concepts::provider::interface::PerFileHandle::Unsupported }
        fn manifests(&self) -> &'static [ManifestName] { &[] }
        fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole { PrimaryFileRole::Source }
        fn entry_source(&self) -> crate::project::concepts::project_entry::interface::ProjectEntrySource<'_, Self> { crate::project::concepts::project_entry::interface::ProjectEntrySource::Absent }
        fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<()>, ProjectError> { Ok(Resolved::empty()) }
    }
    absent_unit_readers! {
        package_dependency => ryo_relations::catalog::schema::PackageDependency,
        workspace_member => ryo_relations::catalog::schema::WorkspaceMember,
        source_dependency => ryo_relations::catalog::schema::SourceDependency,
        analyzed_source => ryo_relations::catalog::schema::AnalyzedSource,
        file_package => ryo_relations::catalog::schema::FilePackage,
        module_identity => ryo_relations::catalog::schema::ModuleIdentity,
        project_namespace_membership => ryo_relations::catalog::schema::ProjectNamespaceMembership,
        manifest_diagnostic => ryo_relations::catalog::schema::ManifestDiagnostic,
    }
}

struct RecordingRegistrar<Trees, S> {
    trees: Trees,
    tokens: S,
    tables: AtomicUsize,
    registrations: Arc<AtomicUsize>,
}
impl<
    T: FileTrees,
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
> RegistrarServicePort for RecordingRegistrar<T, S>
{
    type Trees = T;
    type Table = S;
    fn trees(&self) -> &T {
        &self.trees
    }
    fn symbol_table(&self) -> S {
        let _previous = self.tables.fetch_add(1, Ordering::SeqCst);
        self.tokens.clone()
    }
}
fn record(
    counter: &AtomicUsize,
    name: LanguageName,
    build: LanguageBuild,
) -> (LanguageName, LanguageBuild) {
    assert_eq!(counter.fetch_add(1, Ordering::SeqCst), 0);
    (name, build)
}
fn syntax_error_shape() -> Shape {
    Shape::from(
        [
            ("id", CellKind::Node),
            ("message", CellKind::Symbol),
            ("phase", CellKind::Symbol),
            ("impact", CellKind::Symbol),
            ("code", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    )
}

#[test]
fn visit_parses_once_per_file() {
    let registered = Recorder::default();
    let chosen = registered.clone();
    let storage = Recorder::default();
    let parses = Arc::new(AtomicUsize::new(0_usize));
    let observed = Arc::clone(&parses);
    let dictionaries = crate::author::types_test::fixture_symbols::new(storage.clone());
    let walk = worker_fixture::numbered(
        move || CountingWalk {
            language: NativeExtension(".src"),
            parses: Arc::clone(&observed),
            diagnostics: crate::author::concepts::diagnostics::factory::new(
                chosen.clone(),
                dictionaries.clone(),
                ryo_relations::cells::factory::new(Off),
            ),
            recorder: chosen.clone(),
        },
        crate::author::types_test::fixture_symbols::new(storage.clone()),
        || {
            crate::author::concepts::token_words::factory::new(
                author_fixture::table(),
                registered.clone(),
            )
        },
        registered.clone(),
        crate::author::types_test::fixture_trees::new(registered.clone()),
    );
    let walk = walk.expect("CountingWalk constructs NumberedWalk");
    assert_eq!(
        walk.coverage(Relation::Scope),
        Coverage::Absent(AbsenceCause::NotYetRead),
        "coverage answers before any file is walked"
    );
    let mut store = test_tables::open_worker(Off);
    let prepared = store.prepare(&syntax_error_shape());
    let mut reader = walk.open();
    let mut symbols = Symbols::empty();
    let request = WalkRequest {
        path: SourcePath::from("file.src"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(&b"hello"[..]),
        fields: FieldRequest::Unwanted,
        fills: FillDemand::Unwanted,
    };
    let (mut filled_errors, mut seen_words, mut seen_notes) = (0_usize, 0_usize, Vec::new());
    let result = worker_fixture::deliver(
        &mut reader,
        VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Wanted,
        },
        &mut symbols,
        &mut CaptureFile {
            store: &mut store,
            prepared: &prepared,
            filled_errors: &mut filled_errors,
            seen_words: &mut seen_words,
            seen_notes: &mut seen_notes,
        },
    );
    let () = result.expect("visit succeeds");
    assert_eq!(
        parses.load(Ordering::SeqCst),
        1_usize,
        "parser runs once per file"
    );
    assert_eq!(
        filled_errors, 1_usize,
        "filled relation reads from single walk state"
    );
    assert_eq!(
        seen_words, 2_usize,
        "token words populated when WordRequest::Wanted"
    );
    assert_eq!(
        seen_notes, b"note",
        "notes written when NoteRequest::Wanted"
    );
    assert_lazy_fill_attribution(&registered, &storage);
}

fn assert_lazy_fill_attribution(registered: &Recorder, storage: &Recorder) {
    let thread = std::thread::current().id();
    let snapshot = registered.snapshot().expect("closed reader points");
    let points = &snapshot.threads[&thread].points;
    assert_eq!(points["language.token_words"].calls, 1);
    assert_eq!(points["language.token_words"].counts["elements"], 2);
    assert_eq!(points["language.fill.function"].calls, 1);
    assert_eq!(points["language.fill.function"].outcomes["absent"], 1);
    let other = storage.snapshot().expect("closed storage points");
    assert!(
        other
            .threads
            .values()
            .all(|log| !log.points.contains_key("language.fill.function")
                && !log.points.contains_key("language.token_words")),
        "the reader owns lazy fill attribution even with a different tree and dictionary recorder"
    );
}

#[test]
fn detected_visits_use_the_same_recognition_policy_as_registration() {
    let instances = AtomicUsize::new(0);
    let factory = move || CountingWalk {
        language: if instances.fetch_add(1, Ordering::SeqCst) == 0 {
            NativeExtension(".src")
        } else {
            NativeExtension(".other")
        },
        parses: Arc::default(),
        diagnostics: crate::author::concepts::diagnostics::factory::new(
            Off,
            crate::author::types_test::fixture_symbols::new(Off),
            ryo_relations::cells::factory::new(Off),
        ),
        recorder: Off,
    };
    let walk = worker_fixture::numbered(
        factory,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    )
    .expect("checked provider");
    let mut reader = walk.open();
    let mut symbols = Symbols::empty();
    for (path, recognition, expected) in [
        ("file.src", Recognition::Reads, Ok(())),
        (
            "file.other",
            Recognition::Declines,
            Err(WalkError::Unsupported),
        ),
    ] {
        let request = WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&b"hello"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        assert_eq!(walk.recognizes(request.path), recognition);
        let result = worker_fixture::observe(
            &mut reader,
            VisitRequest {
                request,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Unwanted,
            },
            &mut symbols,
            |_, _| {},
        );
        assert_eq!(result, expected);
    }
}

#[test]
fn word_request_controls_token_word_population() {
    let kit = Recorder::default();
    let storage = Recorder::default();
    let chosen = kit.clone();
    let parses = Arc::new(AtomicUsize::new(0_usize));
    let Ok(walk) = worker_fixture::numbered(
        move || CountingWalk {
            language: NativeExtension(".src"),
            parses: Arc::clone(&parses),
            diagnostics: crate::author::concepts::diagnostics::factory::new(
                chosen.clone(),
                crate::author::types_test::fixture_symbols::new(chosen.clone()),
                ryo_relations::cells::factory::new(Off),
            ),
            recorder: chosen.clone(),
        },
        crate::author::types_test::fixture_symbols::new(storage.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), kit.clone()),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    ) else {
        panic!("CountingWalk constructs NumberedWalk");
    };
    let mut reader = walk.open();
    let mut symbols = Symbols::empty();
    let mut buffers = Vec::new();
    for (ordinal, source, words, expected) in [
        (
            1_u32,
            "red blue red",
            WordRequest::Wanted,
            &[None, Some("red"), Some("blue"), Some("red")][..],
        ),
        (2, "green", WordRequest::Wanted, &[None, Some("green")][..]),
        (3, "ignored", WordRequest::Unwanted, &[][..]),
    ] {
        author_fixture::table().clear_symbols(&mut symbols);
        let request = WalkRequest {
            path: SourcePath::from("file.src"),
            file: FileId::from(ordinal),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        let mut seen = false;
        worker_fixture::observe(
            &mut reader,
            VisitRequest {
                request,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words,
            },
            &mut symbols,
            |file, arena| {
                seen = true;
                assert_eq!(file.words.len(), expected.len());
                if !file.words.is_empty() {
                    buffers.push(file.words.as_ptr());
                }
                for (&symbol, spelling) in file.words.iter().zip(expected) {
                    match spelling {
                        None => {
                            assert_eq!(symbol, ryo_relations::terms::types::Symbol::NO_SYMBOL);
                        }
                        Some(text) => assert_eq!(
                            author_fixture::table().text_of(arena, request.source, symbol),
                            crate::author::concepts::symbol_table::types::SymbolText::Text(
                                NameText::from(*text)
                            ),
                        ),
                    }
                }
            },
        )
        .expect("reader delivers each file");
        assert!(seen);
    }
    assert_eq!(buffers.len(), 2);
    assert_eq!(
        buffers[0], buffers[1],
        "shorter batch reuses the worker's allocation"
    );
    let snapshot = kit.snapshot().expect("closed measurements");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["language.numbered_visit"].calls, 3);
    assert_eq!(
        points["language.token_words"].calls, 2,
        "skip unwanted batch"
    );
    assert_eq!(points["language.token_words"].counts["elements"], 6);
    let other = storage.snapshot().expect("closed storage points");
    assert!(
        other
            .threads
            .values()
            .all(|thread| !thread.points.contains_key("language.token_words"))
    );
}

/// Record worker-selected walk checks without opening ordinary spans.
#[derive(Clone, Debug, Default)]
pub(crate) struct WalkLeafLog(pub(crate) Arc<RwLock<Vec<PointName>>>);

impl Instruments for WalkLeafLog {
    type Start = ();
    fn enter(&self, point: PointName) {
        assert_ne!(
            point,
            PointName::from(
                "ryo_language::walk::concepts::parse_memory::service::ParseMemoryService.check_multiplier"
            ),
            "the multiplier is a leaf, even when the linked worker records its own spans"
        );
    }
    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(point);
        operation()
    }
}

struct CaptureFile<'a, T: WorkerTablesServicePort> {
    store: &'a mut T,
    prepared: &'a T::Prepared,
    filled_errors: &'a mut usize,
    seen_words: &'a mut usize,
    seen_notes: &'a mut Vec<u8>,
}
impl<T: WorkerTablesServicePort> NumberedConsumerServicePort for CaptureFile<'_, T> {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
}
impl<T: WorkerTablesServicePort, F: FileFactsServicePort> ConsumeServicePort
    for Bound<'_, CaptureFile<'_, T>, F>
{
    fn consume(self, file: NumberedFile<'_>, _: &mut Symbols) {
        let CaptureFile {
            store,
            prepared,
            filled_errors,
            seen_words,
            seen_notes,
        } = self.0;

        **seen_words = file.words.len();
        **seen_notes = file.notes.as_ref().to_vec();
        let mut sink_one = store.write_filled(prepared);
        let first = F::Fill::from((&mut *self.1, &mut sink_one))
            .fill_exists(Relation::SyntaxError, file.fact_words);
        assert_eq!(
            first,
            FactAnswer::Answered(FillExtent::Asked),
            "syntax error fills"
        );
        let slot = sink_one
            .filled()
            .unwrap_or_else(|err| panic!("filled: {err:?}"));
        let table = store.bound(&slot);
        **filled_errors = usize::from(store.read(&table).rows());

        let mut sink_two = store.write_filled(prepared);
        let second = F::Fill::from((&mut *self.1, &mut sink_two))
            .fill_exists(Relation::Function, file.fact_words);
        assert_eq!(
            second,
            FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
            "refuses"
        );
    }
}
