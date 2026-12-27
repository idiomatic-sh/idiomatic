//! Registration, `link!`, keyed fill dispatch, and syntax contract tests for `walk`.

use super::{
    CountingState, CountingWalk, NativeExtension, RecordingRegistrar, StubProjectUseCase, record,
};
use crate::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use crate::author::errors::FixedNamesError;
use crate::author::types::{ByteSlice, FixedWord, SourcePath};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use crate::connection::concepts::keyed_fill_item::interface::KeyedFillItemServicePort as _;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::vocabulary::types::{WalkKinds, WalkVocabulary};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use crate::connection::interface::ConnectionServicePort as _;
use crate::connection::types::{Fill, FillExtent, LanguageBuild, Recognition};
use crate::project::concepts::linked::interface::LinkedServicePort as _;
use crate::walk::concepts::numbered::service_test::{
    self as worker_fixture, DuplicateFixedWalk, EmptyFixedWalk,
};
use crate::walk::concepts::registrar::interface::RegistrarServicePort;
use crate::walk::concepts::syntax::interface::SyntaxServicePort;
use crate::walk::constants::UNAVAILABLE_CAPABILITY;
use crate::walk::interface::WalkServicePort;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_relations::catalog::schema::{SyntaxErrorRow, TokenLinkColumn};
use ryo_relations::catalog::types::Column;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::description::types::LanguageName;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::{Dictionary, DictionaryRestoreFault, DictionarySnapshot};
use ryo_symbols::lookup::interface::LookupServicePort as Lookup;
use ryo_symbols::lookup::types::{
    DictionaryView, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup,
};
use ryo_table::table::types::{CellWord, Count, NameText, Offset, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{
    DiagnosticRows as FileDiagnostics, Element, FieldCode, FileColumns, FileSummary, KindBits,
};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn link_resolves_input_functions_in_the_callers_scope() {
    fn prepare() -> &'static str {
        "caller-selected"
    }

    let mut registrar = RecordingRegistrar {
        tokens: crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        trees: crate::author::types_test::fixture_trees::new(Off),
        tables: AtomicUsize::default(),
        registrations: Arc::default(),
    };
    let publications = Arc::clone(&registrar.registrations);
    let (name, _) = crate::link!(
        prepare(),
        walk: || CountingWalk { language: NativeExtension(".src"), parses: Arc::new(AtomicUsize::new(0_usize)), diagnostics:crate::author::concepts::diagnostics::factory::new(Off,crate::author::types_test::fixture_symbols::new(Off),ryo_relations::cells::factory::new(Off)),recorder: Off },
        project: StubProjectUseCase,
        dictionaries: crate::author::types_test::fixture_symbols::new(Off),
        cells:ryo_relations::cells::factory::new(Off),catalog:crate::author::types_test::fixture_terms::catalog(Off),description:ryo_relations::description::factory::new(Off),instruments: Off,
        register: &mut registrar, publish: |_,name,build|record(&publications,name,build),
    )
    .expect("link using the caller's name");
    assert_eq!(name.as_ref(), "caller-selected");
    assert_eq!(registrar.registrations.load(Ordering::SeqCst), 1);
}

#[test]
fn link_rejects_invalid_vocabulary_before_selecting_a_table_or_registering() {
    let mut registrar = RecordingRegistrar {
        tokens: crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        trees: crate::author::types_test::fixture_trees::new(Off),
        tables: AtomicUsize::default(),
        registrations: Arc::default(),
    };
    let publications = Arc::clone(&registrar.registrations);
    let empty = crate::link!(
        "empty",
        walk: || EmptyFixedWalk,
        project: StubProjectUseCase,
        dictionaries: crate::author::types_test::fixture_symbols::new(Off),
        cells:ryo_relations::cells::factory::new(Off),catalog:crate::author::types_test::fixture_terms::catalog(Off),description:ryo_relations::description::factory::new(Off),instruments: Off,
        register: &mut registrar, publish: |_,name,build|record(&publications,name,build),
    );
    assert_eq!(
        empty,
        Err(FixedNamesError::Empty {
            place: FixedWord::from(1_u32)
        })
    );

    let duplicate = crate::link!(
        "duplicate",
        walk: || DuplicateFixedWalk,
        project: StubProjectUseCase,
        dictionaries: crate::author::types_test::fixture_symbols::new(Off),
        cells:ryo_relations::cells::factory::new(Off),catalog:crate::author::types_test::fixture_terms::catalog(Off),description:ryo_relations::description::factory::new(Off),instruments: Off,
        register: &mut registrar, publish: |_,name,build|record(&publications,name,build),
    );
    assert_eq!(
        duplicate,
        Err(FixedNamesError::Twice {
            first: FixedWord::from(0_u32),
            again: FixedWord::from(2_u32),
        })
    );
    assert_eq!(registrar.tables.load(Ordering::SeqCst), 0);
    assert_eq!(registrar.registrations.load(Ordering::SeqCst), 0);
}

#[test]
fn link_macro_and_unavailable_capability_constant() {
    let mut registrar = RecordingRegistrar {
        tokens: crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        trees: crate::author::types_test::fixture_trees::new(Off),
        tables: AtomicUsize::default(),
        registrations: Arc::default(),
    };
    let publications = Arc::clone(&registrar.registrations);
    let (name, build) = crate::link!(
        "sample",
        walk: || CountingWalk { language: NativeExtension(".src"), parses: Arc::new(AtomicUsize::new(0_usize)), diagnostics:crate::author::concepts::diagnostics::factory::new(Off,crate::author::types_test::fixture_symbols::new(Off),ryo_relations::cells::factory::new(Off)),recorder: Off },
        project: StubProjectUseCase,
        dictionaries: crate::author::types_test::fixture_symbols::new(Off),
        cells:ryo_relations::cells::factory::new(Off),catalog:crate::author::types_test::fixture_terms::catalog(Off),description:ryo_relations::description::factory::new(Off),instruments: Off,
        register: &mut registrar, publish: |_,name,build|record(&publications,name,build),
    )
    .expect("link! registers through custom LanguageRegistration");
    assert_eq!(registrar.tables.load(Ordering::SeqCst), 1);
    assert_eq!(registrar.registrations.load(Ordering::SeqCst), 1);
    assert_eq!(
        name.as_ref(),
        "sample",
        "preserves registered language name"
    );
    assert!(!build.as_ref().is_empty(), "records crate package version");
    let ordinary = crate::link!(
        "sample",
        walk: || CountingWalk { language: NativeExtension(".src"), parses: Arc::new(AtomicUsize::new(0_usize)), diagnostics:crate::author::concepts::diagnostics::factory::new(Off,crate::author::types_test::fixture_symbols::new(Off),ryo_relations::cells::factory::new(Off)),recorder: Off },
        project: StubProjectUseCase,
        dictionaries: crate::author::types_test::fixture_symbols::new(Off),
        cells:ryo_relations::cells::factory::new(Off),catalog:crate::author::types_test::fixture_terms::catalog(Off),description:ryo_relations::description::factory::new(Off),instruments: Off,
        register: &mut crate::walk::concepts::registrar::factory::new(crate::author::concepts::token_words::factory::new(author_fixture::table(),Off),crate::author::types_test::fixture_trees::new(Off),Off),
    )
    .expect("link! builds ordinary LanguageConnection");
    assert_eq!(ordinary.as_ref().identity.name.as_ref(), "sample");
    assert_eq!(
        ordinary
            .as_ref()
            .walk
            .recognizes(SourcePath::from("file.src")),
        Recognition::Reads
    );
    assert_eq!(
        ordinary
            .as_ref()
            .walk
            .recognizes(SourcePath::from("file.txt")),
        Recognition::Declines
    );
    assert!(
        !<&str>::from(UNAVAILABLE_CAPABILITY).is_empty(),
        "UNAVAILABLE_CAPABILITY non-empty"
    );
}

struct CountingDiagnostics<I: Instruments, D> {
    diagnostics: D,
    instruments: I,
}

crate::fills! {
    CountingDiagnostics<I,D:DiagnosticsServicePort> => ryo_relations::catalog::schema::SyntaxError, file<'f>(CountingState<'f>) |file,words,rows,_kit,owner| {

        for row in owner.diagnostics
            .write_diagnostics(FileDiagnostics::from(file.tree),file.file,words){rows.write(row);}
    }
}

struct MethodDiagnostics<D> {
    diagnostics: D,
    instruments: NestedFillProbe,
}

impl<D: DiagnosticsServicePort + Clone + Send + Sync + 'static> MethodDiagnostics<D> {
    crate::fills! {
        method MethodDiagnostics, self, kit = &self.instruments;
        fn fill(file: &mut CountingState<'_>, words: &mut Dictionary, rows: &mut impl Rows<SyntaxErrorRow>) {

            for row in self.diagnostics
                .write_diagnostics(FileDiagnostics::from(file.tree), file.file, words){rows.write(row);}
        }
    }
}

#[derive(Clone)]
struct NestedFillProbe {
    events: Arc<AtomicUsize>,
    expected: PointName,
}

impl Instruments for NestedFillProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        let event = self.events.fetch_add(1, Ordering::SeqCst);
        if point == instrumentation::point_literal(b"symbols.intern") {
            // Each row interns its message, phase, impact and code.
            assert!(
                matches!(event, 2 | 4 | 6 | 8),
                "intern outside the diagnostic batch"
            );
        } else if point == instrumentation::point_literal(b"language.diagnostics.rows") {
            assert_eq!(event, 1, "diagnostics must enter inside the provider item");
        } else {
            assert_eq!(event, 0, "the item must enter first");
            assert_eq!(point, self.expected);
        }
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let event = self.events.fetch_add(1, Ordering::SeqCst);
        if start == instrumentation::point_literal(b"symbols.intern") {
            assert!(matches!(event, 3 | 5 | 7 | 9));
        } else if start == instrumentation::point_literal(b"language.diagnostics.rows") {
            assert_eq!(event, 10);
            let [count] = counts else {
                panic!("one diagnostic row count")
            };
            assert_eq!(u64::from(count.value), 1);
        } else {
            assert_eq!(event, 11, "the provider item must leave last");
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[test]
fn diagnostic_filler_lends_the_same_worker_to_the_nested_batch() {
    let kit = NestedFillProbe {
        events: Arc::default(),
        expected: PointName::from(concat!(module_path!(), "::CountingDiagnostics.fill")),
    };
    let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let writer = tree.writer(Count::from(2));
    writer.enter_node(KindBits::from(1), FieldCode::NO_FIELD, Offset::from(0));
    writer.diagnose(Offset::from(0), Offset::from(1), NameText::from("bad"));
    writer.leave_node(Offset::from(1));
    let mut file = CountingState {
        tree: writer.finished().as_ref(),
        file: FileId::from(3),
    };
    let mut words = crate::author::types_test::fixture_symbols::new(kit.clone())
        .layer(&FrozenDictionary::empty());
    let mut rows = ProjectFileRows::empty();
    let diagnostics = CountingDiagnostics {
        diagnostics: crate::author::concepts::diagnostics::factory::new(
            kit.clone(),
            crate::author::types_test::fixture_symbols::new(kit.clone()),
            ryo_relations::cells::factory::new(Off),
        ),
        instruments: kit.clone(),
    };
    let answer = FillDispatch::fill_all(
        &mut crate::fills!(@bind &diagnostics,&mut rows),
        crate::connection::types::FillContext {
            file: &mut file,
            words: &mut words,
        },
    );
    assert_eq!(answer, Fill::Written(FillExtent::Asked));
    assert_eq!(
        kit.events.load(Ordering::SeqCst),
        12,
        "exactly one nested batch"
    );

    let method_kit = NestedFillProbe {
        events: Arc::default(),
        expected: PointName::from(concat!(module_path!(), "::MethodDiagnostics.fill")),
    };
    let mut method_words = crate::author::types_test::fixture_symbols::new(method_kit.clone())
        .layer(&FrozenDictionary::empty());
    let mut method_rows = ProjectFileRows::empty();
    MethodDiagnostics {
        diagnostics: crate::author::concepts::diagnostics::factory::new(
            method_kit.clone(),
            crate::author::types_test::fixture_symbols::new(method_kit.clone()),
            ryo_relations::cells::factory::new(Off),
        ),
        instruments: method_kit.clone(),
    }
    .fill(&mut file, &mut method_words, &mut method_rows);
    assert_eq!(
        method_kit.events.load(Ordering::SeqCst),
        12,
        "one nested method batch"
    );
    assert_ne!(method_rows, ProjectFileRows::empty());
    assert_eq!(method_rows, rows);
}

#[derive(Clone, Default)]
struct RegistrationProbe(Arc<AtomicUsize>);
impl Instruments for RegistrationProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        if point == instrumentation::point_literal(b"language.connection.register") {
            assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 0);
        }
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if start == instrumentation::point_literal(b"language.connection.register") {
            assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 1);
            assert_eq!(counts.len(), 0);
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[derive(Clone)]
struct RegistrationDictionaries<D> {
    factory: D,
    layers: Arc<AtomicUsize>,
}

impl<D: Dictionaries<Instruments = RegistrationProbe>> Lookup for RegistrationDictionaries<D> {
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount {
        self.factory.count(words)
    }
    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup {
        self.factory.find(words, text)
    }
    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a> {
        self.factory.text(words, id)
    }
}
impl<D: Dictionaries<Instruments = RegistrationProbe>> Dictionaries
    for RegistrationDictionaries<D>
{
    type Instruments = RegistrationProbe;
    fn layer(&self, base: &FrozenDictionary) -> Dictionary {
        let _previous = self.layers.fetch_add(1, Ordering::SeqCst);
        self.factory.layer(base)
    }
    fn seeded(&self, words: &FrozenDictionary) -> Dictionary {
        self.factory.seeded(words)
    }
    fn base<'a>(&self, words: &'a Dictionary) -> &'a FrozenDictionary {
        self.factory.base(words)
    }
    fn clear(&self, words: &mut Dictionary) {
        self.factory.clear(words);
    }
    fn share(&self, words: &Dictionary) -> FrozenDictionary {
        self.factory.share(words)
    }
    fn freeze(&self, words: Dictionary) -> FrozenDictionary {
        self.factory.freeze(words)
    }
    fn intern(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        self.factory.intern(words, text)
    }
    fn reserve(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        self.factory.reserve(words, text)
    }
    fn intern_all<B, E>(
        &self,
        batch: &mut ryo_symbols::intern::types::InternBatch<'_>,
        input: impl IntoIterator<Item = Result<B, E>>,
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        self.factory.intern_all(batch, input)
    }
    fn snapshot_frozen(&self, words: &FrozenDictionary) -> DictionarySnapshot {
        self.factory.snapshot_frozen(words)
    }
    fn restore_frozen(
        &self,
        snapshot: DictionarySnapshot,
    ) -> Result<FrozenDictionary, DictionaryRestoreFault> {
        self.factory.restore_frozen(snapshot)
    }
}

#[test]
fn preparing_a_custom_registration_defers_the_selected_policy() {
    let registrar = RecordingRegistrar {
        tokens: crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        trees: crate::author::types_test::fixture_trees::new(Off),
        tables: AtomicUsize::default(),
        registrations: Arc::default(),
    };
    let walk = worker_fixture::numbered(
        || CountingWalk {
            language: NativeExtension(".src"),
            parses: Arc::new(AtomicUsize::new(0)),
            diagnostics: crate::author::concepts::diagnostics::factory::new(
                Off,
                crate::author::types_test::fixture_symbols::new(Off),
                ryo_relations::cells::factory::new(Off),
            ),
            recorder: Off,
        },
        crate::author::types_test::fixture_symbols::new(Off),
        || RegistrarServicePort::symbol_table(&registrar),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    )
    .expect("checked walk");
    let pending = || {
        let _connection = crate::connection::factory::new(
            walk,
            crate::link!(@project StubProjectUseCase,Off,author_fixture::table()),
            Off,
        );
        record(
            &registrar.registrations,
            LanguageName::from(String::from("custom")),
            LanguageBuild::from(String::from("caller")),
        )
    };
    assert_eq!(registrar.registrations.load(Ordering::SeqCst), 0);
    let (name, build) = pending();
    assert_eq!(registrar.registrations.load(Ordering::SeqCst), 1);
    assert_eq!(name.as_ref(), "custom");
    assert_eq!(build.as_ref(), "caller");
}

#[test]
fn binding_a_language_does_not_publish_it_before_registration() {
    let kit = RegistrationProbe::default();
    let chosen = kit.clone();
    let registrar = crate::walk::concepts::registrar::factory::new(
        crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        crate::author::types_test::fixture_trees::new(kit.clone()),
        kit.clone(),
    );
    let walk = worker_fixture::numbered(
        move || CountingWalk {
            language: NativeExtension(".src"),
            parses: Arc::new(AtomicUsize::new(0)),
            diagnostics: crate::author::concepts::diagnostics::factory::new(
                chosen.clone(),
                crate::author::types_test::fixture_symbols::new(chosen.clone()),
                ryo_relations::cells::factory::new(Off),
            ),
            recorder: chosen.clone(),
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || RegistrarServicePort::symbol_table(&registrar),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    )
    .expect("checked walk");
    let pending = crate::connection::factory::new(
        walk,
        crate::link!(@project StubProjectUseCase,kit.clone(),author_fixture::table()),
        kit.clone(),
    );
    assert_eq!(kit.0.load(Ordering::SeqCst), 0);
    let linked = pending.connect(
        LanguageName::from(String::from("registered")),
        LanguageBuild::from(String::from("build")),
    );
    assert_eq!(kit.0.load(Ordering::SeqCst), 2);
    assert_eq!(linked.as_ref().identity.name.as_ref(), "registered");
    assert_eq!(linked.as_ref().identity.build.as_ref(), "build");
}

#[test]
fn ordinary_registration_uses_the_numbered_walk_kit_once_and_preserves_the_engines() {
    let kit = RegistrationProbe::default();
    let chosen = kit.clone();
    let layers = Arc::new(AtomicUsize::new(0));
    let original = crate::link!("registered",
        walk: move || CountingWalk{language:NativeExtension(".src"),parses:Arc::new(AtomicUsize::new(0)),diagnostics:crate::author::concepts::diagnostics::factory::new(chosen.clone(),crate::author::types_test::fixture_symbols::new(chosen.clone()),ryo_relations::cells::factory::new(Off)),recorder: chosen.clone()},
        project:StubProjectUseCase,
        dictionaries: RegistrationDictionaries {
            factory: crate::author::types_test::fixture_symbols::new(kit.clone()),
            layers: Arc::clone(&layers),
        },
        cells:ryo_relations::cells::factory::new(Off),catalog:crate::author::types_test::fixture_terms::catalog(Off),description:ryo_relations::description::factory::new(Off), instruments:kit.clone(),
        register: &mut crate::walk::concepts::registrar::factory::new(crate::author::concepts::token_words::factory::new(author_fixture::table(),Off),crate::author::types_test::fixture_trees::new(Off),Off),
    )
    .expect("valid registration");
    let linked = original.clone();
    assert_eq!(linked.as_ref().identity.name.as_ref(), "registered");
    assert_eq!(
        linked.as_ref().identity.build.as_ref(),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(usize::from(linked.as_ref().walk.kind_count()), 3);
    assert_eq!(linked.as_ref().project.manifest_names().len(), 0);
    assert!(Arc::ptr_eq(&original.as_ref().walk, &linked.as_ref().walk));
    assert!(Arc::ptr_eq(
        &original.as_ref().project,
        &linked.as_ref().project
    ));
    assert_eq!(kit.0.load(Ordering::SeqCst), 2);
    assert_eq!(layers.load(Ordering::SeqCst), 1, "fixed vocabulary");
    let _reader = linked.as_ref().walk.open();
    assert_eq!(layers.load(Ordering::SeqCst), 3, "fact and named layers");
}

#[test]
fn ordinal_tracks_declaration_order_and_reserves_zero_for_an_absent_arm() {
    check(&super::super::factory::new(Off));
}
fn check(selector: &impl WalkServicePort) {
    let source = Column::TokenLink(TokenLinkColumn::Source);
    let target = Column::TokenLink(TokenLinkColumn::Target);

    assert_eq!(
        usize::from(selector.key_ordinal(&[source, target], target)),
        2
    );
    assert_eq!(
        usize::from(selector.key_ordinal(&[target, source], target)),
        1
    );
    assert_eq!(usize::from(selector.key_ordinal(&[source], target)), 0);
    assert_eq!(usize::from(selector.key_ordinal(&[], source)), 0);
}

struct MultiArmLinks<I> {
    source: FileId,
    instruments: I,
}

crate::fills! {
    MultiArmLinks<I> => ryo_relations::catalog::schema::TokenLink, file<'f>(CountingState<'f>) |_file, _words, _rows| {}
        key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, _rows, owner| {
            assert_eq!(u64::from(key), 0x0000_0002_0000_0007_u64);
            file.file = owner.source;
        }
        key(Column::TokenLink(TokenLinkColumn::Target)) |file, _words, key, _rows| {
            assert_eq!(u64::from(key), 0x0000_0002_0000_0007_u64);
            file.file = FileId::from(2_u32);
        }
}

#[derive(Clone)]
struct KeyDispatchProbe {
    step: Arc<AtomicUsize>,
    ordinal: u64,
}

impl Instruments for KeyDispatchProbe {
    type Start = ();
    fn enter(&self, point: PointName) {
        assert_eq!(
            self.step.fetch_add(1, Ordering::SeqCst),
            2,
            "provider begins after selection"
        );
        assert_eq!(
            point,
            PointName::from(concat!(module_path!(), "::MultiArmLinks.fill_key"))
        );
    }
    fn leave(&self, (): Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(self.step.fetch_add(1, Ordering::SeqCst), 3);
        let [count, ordinal] = counts else {
            panic!("expected arm count and ordinal")
        };
        assert_eq!(u64::from(count.value), 2);
        assert_eq!(u64::from(ordinal.value), self.ordinal);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        assert_eq!(
            point,
            PointName::from("ryo_language::walk::service::WalkService.key_ordinal")
        );
        assert_eq!(self.step.fetch_add(1, Ordering::SeqCst), 0, "one dispatch");
        let answer = operation();
        assert_eq!(
            self.step.fetch_add(1, Ordering::SeqCst),
            1,
            "the selector excludes provider work"
        );
        answer
    }
}

#[test]
fn keyed_fill_dispatches_once_for_first_second_and_missing_arms() {
    let tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let mut rows = ProjectFileRows::empty();
    for (column, ordinal) in [
        (TokenLinkColumn::Source, 1_u32),
        (TokenLinkColumn::Target, 2_u32),
        (TokenLinkColumn::LinkKind, 0_u32),
    ] {
        let mut file = CountingState {
            tree: tree.as_ref(),
            file: FileId::from(0_u32),
        };
        let kit = KeyDispatchProbe {
            step: Arc::default(),
            ordinal: u64::from(ordinal),
        };
        let mut words = crate::author::types_test::fixture_symbols::new(kit.clone())
            .layer(&FrozenDictionary::empty());
        let links = MultiArmLinks {
            source: FileId::from(1_u32),
            instruments: kit.clone(),
        };
        let selector = crate::walk::factory::new(kit.clone());
        crate::fills!(@bind_keyed &links,&mut rows,&selector).fill_key(
            crate::connection::types::FillContext {
                file: &mut file,
                words: &mut words,
            },
            Column::TokenLink(column),
            CellWord::from(0x0000_0002_0000_0007_u64),
        );
        assert_eq!(file.file, FileId::from(ordinal));
        assert_eq!(
            kit.step.load(Ordering::SeqCst),
            if ordinal == 0 { 2 } else { 4 }
        );
    }
}

struct Grammar(NameText<'static>);

impl SyntaxServicePort for Grammar {
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(vec![NameText::from("root"), self.0]),
            ..WalkVocabulary::empty()
        }
    }

    fn node(&self, file: FileId, at: Position) -> NodeId {
        ryo_relations::cells::factory::new(Off).node_id(file, at)
    }

    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static> {
        if Element::from((table, at)).kind == KindBits::from(1_u16) {
            self.0
        } else {
            NameText::from("root")
        }
    }

    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a> {
        if usize::try_from(u32::from(at)).expect("fixture index")
            < usize::from(FileSummary::from(table).nodes)
        {
            return ByteSlice::EMPTY;
        }
        let span = Element::from((table, at)).span;
        let start = usize::try_from(u32::from(span.start)).expect("fixture offset");
        let end = usize::try_from(u32::from(span.end)).expect("fixture offset");
        ByteSlice::from(<&[u8]>::from(source).get(start..end).unwrap_or_default())
    }
}

/// A worker grammar can borrow a tree owned by another recorder and the original file bytes.
#[test]
fn syntax_contract_preserves_the_selected_vocabulary_and_borrowed_token() {
    let mut tree = FileTrees::empty(&crate::author::types_test::fixture_trees::new(Off));
    let writer = tree.writer(Count::from(2_usize));
    writer.enter_node(
        KindBits::from(0_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    writer.token(
        KindBits::from(1_u16),
        FieldCode::NO_FIELD,
        Offset::from(1_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    let table = writer.finished().as_ref();
    let token = Position::from(1_u32);
    let bytes = b" xy";
    let source = ByteSlice::from(bytes.as_slice());
    let read = |grammar: &Grammar| grammar.token_text(table, source, token);
    for label in ["word", "identifier"] {
        let grammar = Grammar(NameText::from(label));
        assert_eq!(
            grammar.vocabulary().kinds.0,
            ["root", label].map(NameText::from)
        );
        assert_eq!(grammar.kind(table, token), NameText::from(label));
        assert_eq!(
            grammar.node(FileId::from(2_u32), token),
            NodeId::from(0x2_0000_0001_u64)
        );
        let spelling = <&[u8]>::from(read(&grammar));
        assert_eq!(spelling, b"xy");
        assert_eq!(spelling.as_ptr(), bytes.as_ptr().wrapping_add(1));
    }
}
