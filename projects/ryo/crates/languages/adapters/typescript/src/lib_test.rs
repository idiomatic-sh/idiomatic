//! Unit tests for the public `ryo_typescript` crate root entrypoints and point vocabulary.

use crate::domain::manifests::interface::Manifests as _;
use crate::types::TypescriptPoint;
use ryo_language::Connected as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{Files, ManifestName, PrimaryFileRole, SourcePath};
use ryo_language::{
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, MeasurementCount, NumberedWalk,
    OutcomeName, PointName, ProjectUse, WalkEngine as _,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Quiet `Instruments` implementation for root entry tests.
#[derive(Clone, Copy, Debug, Default)]
struct RootQuietInstruments;

impl Instruments for RootQuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Capturing `LanguageRegistration` used to verify `register`.
#[derive(Default)]
struct RootCapturingRegistrar {
    /// Registered language names in call order.
    names: Vec<LanguageName>,
    /// Project usage flag observed from each registered walk.
    project_uses: Vec<ProjectUse>,
}

impl<I: Instruments> LanguageRegistration<I> for RootCapturingRegistrar {
    type Registered = LanguageName;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        _build: LanguageBuild,
        walk: NumberedWalk<W, I, D>,
        _project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        self.names.push(name.clone());
        self.project_uses.push(walk.uses_project());
        name
    }
}

type WorkerEvents = Vec<(&'static str, bool)>;

/// Selected events observed on the worker passed to the root.
#[derive(Clone, Default)]
struct WorkerTrace(Arc<std::sync::Mutex<WorkerEvents>>);

impl WorkerTrace {
    fn record(&self, point: &'static str, entering: bool) {
        if matches!(
            point,
            "language.vocabulary"
                | "OrderedFields.names"
                | "typescript.walk.recognize"
                | "NoteExtractor.noted"
                | "NameWriter.parameter_rows"
                | "NameWriter.annotates_rows"
                | "NameWriter.inherits_rows"
                | "TracedNumbers.exactness_of"
                | "LineIndexer.line_starts"
                | "NumericWriter.numeric_literal_rows"
                | "PackageAssembler.assembled"
                | "CatalogResolver.resolved"
                | "LinkResolver.linked"
                | "PackageDependencyItem.read"
                | "SourceDependencyItem.read"
                | "Selected.catalog"
                | "Selected.link"
        ) {
            self.0.lock().expect("trace lock").push((point, entering));
        }
    }

    fn assert_complete(&self) {
        let outer = "language.vocabulary";
        let inner = "OrderedFields.names";
        let recorded = std::mem::take(&mut *self.0.lock().expect("trace lock"));
        assert_eq!(
            recorded,
            [(outer, true), (inner, true), (inner, false), (outer, false)]
        );
    }
}

impl Instruments for WorkerTrace {
    type Start = &'static str;
    fn enter(&self, point: PointName) -> Self::Start {
        let full = <&str>::from(point);
        let name = full.rsplit_once("::").map_or(full, |(_, name)| name);
        self.record(name, true);
        name
    }
    fn leave(&self, start: Self::Start, _: &[MeasurementCount]) {
        self.record(start, false);
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

#[test]
fn both_roots_record_field_names_inside_the_walk_vocabulary_span() {
    let trace = WorkerTrace::default();
    let _connection = crate::linked(trace.clone()).expect("link TypeScript");
    trace.assert_complete();
    let _name = crate::register(
        trace.clone(),
        ryo_language::DictionaryFactory::new(trace.clone()),
        &mut RootCapturingRegistrar::default(),
    )
    .expect("register TypeScript");
    trace.assert_complete();
}

#[test]
fn notes_and_name_rows_record_on_the_linked_worker() {
    use crate::fixtures::contract::ColumnSink;
    use crate::outbound::notes::factory::postcard;
    use crate::outbound::notes::interface::NotesOutboundPort as _;
    use ryo_language::{
        ByteSlice, Demand, FactAnswer, FieldRequest, FileId, LanguageNaming, NoteRequest, Relation,
        SourcePath, VisitRequest, WalkRequest, WordRequest,
    };
    let trace = WorkerTrace::default();
    let linked = crate::linked(trace.clone()).expect("link TypeScript");
    trace.assert_complete();
    let walk = linked.walk();
    let mut reader = walk.open();
    // Keep the tree's recorder independent from the one registered with the walk.
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(WorkerTrace::default()));
    let mut symbols = ryo_language::Symbols::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("names.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(
                b"import {Base} from './base'; class Child extends Base {} function id(value: string) {return value;} const n = 1;"
                    .as_slice(),
            ),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Unwanted,
    };
    reader
        .visit(request, &mut tree, &mut symbols, &mut |file, _| {
            let note = postcard(RootQuietInstruments)
                .note_in(file.notes.as_slice())
                .expect("linked project note");
            assert_eq!(note.imports.len(), 1);
            let import = &note.imports[0];
            assert_eq!(&*import.specifier.0, "./base");
            assert_eq!(u32::from(import.start), 0);
            assert_eq!(u32::from(import.end), 28);
            for relation in [
                Relation::Parameter,
                Relation::Annotates,
                Relation::Inherits,
                Relation::SourceLocation,
                Relation::NumericLiteral,
            ] {
                let mut sink = ColumnSink::default();
                let answer = file
                    .facts
                    .fill(relation, &Demand::Exists, file.fact_words, &mut sink);
                assert!(matches!(answer, FactAnswer::Answered(_)), "{relation:?}");
            }
        })
        .expect("visit names.ts");
    let recorded = std::mem::take(&mut *trace.0.lock().expect("trace lock"));
    assert_eq!(
        recorded,
        [
            ("typescript.walk.recognize", true),
            ("typescript.walk.recognize", false),
            ("NoteExtractor.noted", true),
            ("NoteExtractor.noted", false),
            ("NameWriter.parameter_rows", true),
            ("NameWriter.parameter_rows", false),
            ("NameWriter.annotates_rows", true),
            ("NameWriter.annotates_rows", false),
            ("NameWriter.inherits_rows", true),
            ("NameWriter.inherits_rows", false),
            ("LineIndexer.line_starts", true),
            ("LineIndexer.line_starts", false),
            ("NumericWriter.numeric_literal_rows", true),
            ("NumericWriter.numeric_literal_rows", false),
        ]
    );
}

#[test]
fn linked_succeeds() {
    let connection = crate::linked(RootQuietInstruments).expect("linked() must succeed");
    assert_eq!(connection.name().as_ref(), "typescript");
}

#[test]
fn register_delivers_typescript_walk() {
    let mut registrar = RootCapturingRegistrar::default();
    let registered = crate::register(
        RootQuietInstruments,
        ryo_language::DictionaryFactory::new(RootQuietInstruments),
        &mut registrar,
    )
    .expect("register() must succeed");
    assert_eq!(registered.as_ref(), "typescript");
    assert_eq!(registrar.names.len(), 1_usize);
    assert_eq!(registrar.project_uses, vec![ProjectUse::Ignores]);
}

#[test]
fn typescript_point_maps_every_variant_to_distinct_point_name() {
    let names = [
        PointName::from(TypescriptPoint::WalkRecognize),
        PointName::from(TypescriptPoint::WalkSyntax),
        PointName::from(TypescriptPoint::WalkFinished),
    ];
    for (idx, first) in names.iter().enumerate() {
        for second in names.iter().skip(idx + 1_usize) {
            assert_ne!(
                first, second,
                "each TypescriptPoint must map to a distinct PointName"
            );
        }
    }
}

#[test]
fn fixtures_bundle_covers_every_kind_and_reads_fixture_bytes() {
    use ryo_language::walk::interface::WalkUseCase as _;
    let bundle = crate::fixtures::expected();
    assert!(
        !bundle.kinds.is_empty(),
        "TypeScript fixture bundle must list every syntax kind"
    );
    for entry in &bundle.kinds {
        assert!(!entry.kind.0.is_empty());
        assert!(u16::from(entry.bits) < u16::MAX);
        assert!(matches!(
            entry.sample,
            crate::fixtures::contract::Sample::Node(_)
                | crate::fixtures::contract::Sample::Token(_)
                | crate::fixtures::contract::Sample::Unread(_)
        ));
    }
    assert!(
        bundle.relations.len() + bundle.manifests.len() + bundle.unfilled.len() > 0_usize
            || size_of::<crate::fixtures::contract::Expected>() == 0_usize
            || size_of::<crate::fixtures::contract::ManifestExpected>() == 0_usize
            || size_of::<crate::fixtures::contract::Unfilled>() == 0_usize
    );
    let walk = crate::fixtures::contracts::walk();
    assert_eq!(walk.uses_project(), ProjectUse::Ignores);
    let sample = "function sample(): number { return 1; }\n";
    let slice = crate::fixtures::contract::bytes_of(sample);
    assert_eq!(<&[u8]>::from(slice).len(), sample.len());
    assert_ne!(crate::cases::Word::Fails, crate::cases::Word::Rejects);
    let read = crate::fixtures::reading::reading::<
        crate::domain::relations::collections::relations::function::item::FunctionItem<
            crate::fixtures::contract::QuietKit,
        >,
    >(sample);
    assert_eq!(read.rows, 1_usize);
    assert!(read.columns > 0_usize);
    crate::domain::relations::collections::relations::fixtures::contract::check::<
        crate::domain::relations::collections::relations::function::item::FunctionItem<
            crate::fixtures::contract::QuietKit,
        >,
    >();
    let walked = crate::outbound::syntax::fixtures::library::walk()(sample);
    assert_ne!(walked.len(), 0_usize);
    let diffs = crate::outbound::syntax::fixtures::library::oracle()(sample);
    assert_eq!(diffs.len(), 0_usize);
}

#[test]
fn an_invalid_host_stays_claimed_but_yields_no_partial_script() {
    use crate::EmbeddedReaders as _;
    use ryo_language::{ByteSlice, SourcePath};
    let readers = crate::TypeScriptEmbeddedReaders {
        vue: crate::vue(RootQuietInstruments),
        svelte: crate::svelte(RootQuietInstruments),
    };
    let malformed = ByteSlice::from(b"<script>let a;</script>\xff".as_slice());
    for path in ["view.vue", "view.svelte"] {
        let claimed = SourcePath::from(path);
        let valid = readers
            .stretches(
                claimed,
                ByteSlice::from(b"<script>let a;</script>".as_slice()),
            )
            .expect("recognized component");
        assert_eq!(valid.len(), 1);
        assert_eq!(
            readers
                .stretches(claimed, malformed)
                .map(|blocks| blocks.len()),
            Some(0)
        );
    }
    assert!(
        readers
            .stretches(SourcePath::from("file.ts"), malformed)
            .is_none()
    );
}

/// Classifier that checks the exact manifest list received from the selected reader.
struct CheckingFiles(Arc<AtomicUsize>);

impl Files for CheckingFiles {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        let names: Vec<_> = names.map(<&str>::from).collect();
        assert_eq!(names, ["package.json"]);
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        if <&str>::from(path)
            .rsplit('/')
            .next()
            .is_some_and(|base| names.contains(&base))
        {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }
}

/// Classification is independent of the production project's broader manifest list.
#[test]
fn project_classifies_only_manifests_claimed_by_the_selected_reader() {
    use crate::inbound::use_cases::project::fixtures::fake_project;
    use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
    use ryo_language::project::interface::ProjectUseCase as _;
    let calls = Arc::new(AtomicUsize::new(0));
    let contract = fake_project(ManifestReadingFake, CheckingFiles(Arc::clone(&calls)));
    assert_eq!(
        contract.primary_role(SourcePath::from("web/package.json")),
        PrimaryFileRole::Configuration
    );
    assert_eq!(
        contract.primary_role(SourcePath::from("web/tsconfig.json")),
        PrimaryFileRole::Source
    );
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

/// A syntax substitution must also select the associated numeric writer.
#[test]
fn numeric_projection_uses_the_selected_syntax_reader() {
    use crate::domain::file_view::service::FileViewService;
    use crate::domain::relations::interface::ReadNumbers as _;
    use crate::domain::syntax_reading::interface::WriteNumbers as _;
    use crate::inbound::use_cases::walk::fixtures::TokenChildrenOnly;
    use ryo_language::{Flag, NameText};
    let trace = WorkerTrace::default();
    let readers = crate::relation_readers(
        trace.clone(),
        crate::fixtures::name_facts(trace.clone()),
        TokenChildrenOnly::new(trace.clone()),
        FileViewService::new(trace.clone(), ryo_language::CellsService),
        crate::domain::model::service::ModelService::new(trace.clone(), ryo_language::KeysService),
    );
    assert_eq!(
        readers.numbers().exactness_of(
            NameText::from("float"),
            NameText::from("1"),
            NameText::from("1")
        ),
        Flag::Raised
    );
    assert_eq!(
        *trace.0.lock().expect("trace lock"),
        [
            ("TracedNumbers.exactness_of", true),
            ("TracedNumbers.exactness_of", false)
        ]
    );
}

#[test]
fn recognition_still_records_once_with_a_substitute_host_reader() {
    use crate::inbound::use_cases::walk::fixtures::EmptyEmbeddedReaders;
    use crate::inbound::use_cases::walk::use_case::ScriptSelection as _;
    use ryo_language::{ByteSlice, SourcePath};
    let trace = WorkerTrace::default();
    let scripts = crate::ScriptSelectionService::new(
        trace.clone(),
        crate::domain::language::service::LanguageService::new(trace.clone()),
        EmptyEmbeddedReaders,
    );
    for path in ["first.ts", "second.js"] {
        assert_eq!(
            scripts.recognizes(SourcePath::from(path)),
            ryo_language::Recognition::Reads
        );
        assert_eq!(
            scripts.recognizes(SourcePath::from("empty.host")),
            ryo_language::Recognition::Declines
        );
        let selected = scripts
            .select(SourcePath::from(path), ByteSlice::from(b"x;".as_slice()))
            .expect("native script");
        assert!(matches!(
            selected,
            crate::domain::syntax::types::Scripting::Own(_)
        ));
        let events = std::mem::take(&mut *trace.0.lock().expect("trace lock"));
        assert_eq!(
            events,
            [
                ("typescript.walk.recognize", true),
                ("typescript.walk.recognize", false)
            ]
        );
    }
}

/// A host that claims an embedded document containing no supported script.
struct EmptyHost;

impl crate::inbound::use_cases::walk::use_case::EmbeddedReaders for EmptyHost {
    fn claims(&self, _: SourcePath<'_>) -> ryo_language::Recognition {
        ryo_language::Recognition::Reads
    }
    fn stretches<'a>(
        &self,
        _: SourcePath<'_>,
        _: ryo_language::ByteSlice<'a>,
    ) -> Option<Vec<crate::domain::syntax::types::Stretch<'a>>> {
        Some(Vec::new())
    }
}

#[test]
fn only_the_host_recognizes_a_document_without_a_supported_script() {
    use crate::inbound::use_cases::walk::use_case::ScriptSelection as _;
    use ryo_language::{ByteSlice, Recognition, SourcePath, WalkError};
    let trace = WorkerTrace::default();
    let scripts = crate::ScriptSelectionService::new(
        trace.clone(),
        crate::domain::language::service::LanguageService::new(trace.clone()),
        EmptyHost,
    );
    let path = SourcePath::from("empty.host");
    assert_eq!(scripts.recognizes(path), Recognition::Reads);
    assert!(matches!(
        scripts.select(path, ByteSlice::from(b"<p/>".as_slice())),
        Err(WalkError::Unsupported)
    ));
    assert_eq!(
        *trace.0.lock().expect("trace lock"),
        [
            ("typescript.walk.recognize", true),
            ("typescript.walk.recognize", false)
        ]
    );
}

/// Observe the real key policy through both preparation and wrapper cleanup.
#[derive(Clone, Default)]
struct TracedKeys(Arc<AtomicUsize>);

impl ryo_language::Keys for TracedKeys {
    fn clear_keys<C, W>(&self, index: &mut ryo_language::RetainedKeyIndex<C, W>) {
        let _prior = self.0.fetch_add(1, Ordering::Relaxed);
        ryo_language::KeysService.clear_keys(index);
    }

    fn intern_key<C, W>(
        &self,
        index: &mut ryo_language::RetainedKeyIndex<C, W>,
        at: ryo_language::Position,
    ) -> ryo_language::InternedKey
    where
        W: std::hash::Hash + Eq + Clone,
    {
        ryo_language::KeysService.intern_key(index, at)
    }

    fn push_key_word<C, W>(
        &self,
        index: &mut ryo_language::RetainedKeyIndex<C, W>,
        word: W,
    ) -> ryo_language::KeyWordPush {
        ryo_language::KeysService.push_key_word(index, word)
    }
}

#[test]
fn walk_uses_selected_keys_on_success_and_rejected_host_cleanup() {
    use ryo_language::{
        ByteSlice, FieldRequest, FileId, LanguageNaming, NoteRequest, VisitRequest, WalkError,
        WalkRequest, WordRequest,
    };
    let keys = TracedKeys::default();
    let kit = RootQuietInstruments;
    let walk = NumberedWalk::from_walk(
        crate::build_walk(kit, keys.clone()),
        ryo_language::DictionaryFactory::new(kit),
        kit,
    )
    .expect("linked vocabulary");
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(kit));
    let mut symbols = ryo_language::Symbols::default();
    let mut visits = 0_usize;
    for (path, text, clears) in [
        ("a.ts", "let a=1;", 2),
        ("empty.vue", "<p/>", 3),
        ("b.ts", "let b=2;", 5),
    ] {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(text.as_bytes()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        let result = reader.visit(request, &mut tree, &mut symbols, &mut |_, _| {
            visits += 1;
        });
        if path == "empty.vue" {
            assert!(matches!(result, Err(WalkError::Unsupported)));
        } else {
            result.expect("walk TypeScript");
        }
        assert_eq!(keys.0.load(Ordering::Relaxed), clears, "{path}");
    }
    assert_eq!(visits, 2);
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("panic.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(b"let c=3;".as_slice()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Unwanted,
    };
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        reader.visit(request, &mut tree, &mut symbols, &mut |_, _| {
            panic!("consumer stopped")
        })
    }));
    let _panic = failure.expect_err("consumer must unwind");
    assert_eq!(
        keys.0.load(Ordering::Relaxed),
        7,
        "unwinding must clear the selected model"
    );
}

/// Make all names emitted by the selected manifest readers observable.
#[derive(Clone, Default)]
struct RecordedNames(Arc<std::sync::Mutex<Vec<String>>>);

impl crate::domain::packages::interface::ManifestSymbols for RecordedNames {
    fn intern(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol {
        self.0
            .lock()
            .expect("names")
            .push(<&str>::from(text).to_owned());
        ryo_language::SymbolTableService.intern(symbols, text)
    }
}

#[test]
fn project_uses_selected_symbols_for_aliases_and_refused_manifests() {
    use crate::inbound::use_cases::project::use_case::TypeScriptManifests;
    use ryo_language::{ProjectFileRows, Relation, Symbols};
    let names = RecordedNames::default();
    let kit = RootQuietInstruments;
    let project = crate::build_project(
        kit,
        crate::PackagesService::new(kit, names.clone(), crate::MergeDeclarations),
        core::convert::identity,
    );
    let readers = project.ports.manifests.readers().clone();
    let project = ryo_language::link!(@project project, kit, TypeScriptManifests, readers);
    let files = &[
        ("package.json", r#"{"dependencies":{"alias":"npm:core@1"}}"#),
        ("bad/package.json", "{"),
    ];
    let mut symbols = Symbols::default();
    for (relation, expected) in [
        (
            Relation::PackageDependency,
            &["alias", "core", "npm:core@1", "", "", ""][..],
        ),
        (
            Relation::ManifestDiagnostic,
            &[
                "file-origin",
                "parse",
                "package.json",
                "unreadable-manifest",
                "EOF while parsing an object at line 1 column 1",
            ][..],
        ),
    ] {
        let request = crate::fixtures::projects::request(files, vec![relation]);
        let rows = request.with_request(|input| {
            let mut rows = ProjectFileRows::default();
            let result = project
                .project(input, &mut symbols, &mut rows)
                .expect("manifest resolution");
            assert_eq!(result.refused.len(), 1);
            rows
        });
        assert_ne!(rows, ProjectFileRows::default());
        assert_eq!(
            std::mem::take(&mut *names.0.lock().expect("names")),
            expected
        );
    }
}

struct ProjectProbe<'a>(&'a WorkerTrace);

impl LanguageRegistration<WorkerTrace> for ProjectProbe<'_> {
    type Registered = LanguageName;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        _: LanguageBuild,
        _: NumberedWalk<W, WorkerTrace, D>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = WorkerTrace>,
        D: ryo_language::Dictionaries<Instruments = WorkerTrace>,
        P: ProjectEngine + 'static,
    {
        assert_project_measurements(self.0, &project);
        name
    }
}

#[test]
fn both_roots_measure_selected_project_workers_only_when_requested() {
    let trace = WorkerTrace::default();
    let connection = crate::linked(trace.clone()).expect("link TypeScript");
    assert_project_measurements(&trace, connection.project());
    let registered = WorkerTrace::default();
    let name = crate::register(
        registered.clone(),
        ryo_language::DictionaryFactory::new(registered.clone()),
        &mut ProjectProbe(&registered),
    )
    .expect("register TypeScript");
    assert_eq!(name.as_ref(), "typescript");
}

fn assert_project_measurements(trace: &WorkerTrace, project: &(impl ProjectEngine + ?Sized)) {
    use ryo_language::{ProjectFileRows, Relation, Symbols};
    trace.assert_complete();
    for relation in [Relation::PackageDependency, Relation::SourceDependency] {
        let owned =
            crate::fixtures::projects::request(crate::fixtures::projects::IMPORTS, vec![relation]);
        let mut rows = ProjectFileRows::default();
        let result = owned
            .with_request(|request| project.project(request, &mut Symbols::default(), &mut rows))
            .expect("resolve project");
        assert_eq!(result.refused, []);
        assert_ne!(rows, ProjectFileRows::default());
        let mut expected = vec![
            ("PackageAssembler.assembled", true),
            ("PackageAssembler.assembled", false),
            ("CatalogResolver.resolved", true),
            ("CatalogResolver.resolved", false),
        ];
        if relation == Relation::SourceDependency {
            expected.extend([
                ("LinkResolver.linked", true),
                ("LinkResolver.linked", false),
            ]);
        }
        let item = if relation == Relation::SourceDependency {
            "SourceDependencyItem.read"
        } else {
            "PackageDependencyItem.read"
        };
        expected.extend([(item, true), (item, false)]);
        assert_eq!(
            std::mem::take(&mut *trace.0.lock().expect("trace lock")),
            expected
        );
    }
}

#[derive(Clone)]
struct Selected(WorkerTrace);

impl crate::domain::catalogs::interface::CatalogProjection for Selected {
    fn exactness(&self, _: &crate::domain::packages::types::Version) -> ryo_language::Flag {
        self.0.measure(PointName::from("Selected.catalog"), || {
            ryo_language::Flag::Raised
        })
    }

    fn revision_of<'a>(
        &self,
        _: &'a crate::domain::packages::types::Version,
        _: ryo_language::DependencyOrigin,
    ) -> crate::domain::packages::types::Spec<'a> {
        crate::domain::packages::types::Spec("selected")
    }
}

impl crate::domain::links::interface::SourceProjection for Selected {
    fn link_span(
        &self,
        _: &crate::domain::links::types::TypeScriptImportLink,
    ) -> ryo_language::ByteSpan {
        self.0.measure(PointName::from("Selected.link"), || {
            ryo_language::ByteSpan {
                start: 42_u32.into(),
                end: 43_u32.into(),
            }
        })
    }

    fn cause_of(
        &self,
        _: &crate::domain::links::types::Unresolved,
    ) -> crate::domain::links::types::Cause {
        crate::domain::links::types::Cause("selected cause".into())
    }
}

#[test]
fn selected_projections_write_dependency_fields_inside_the_linked_item_spans() {
    use crate::domain::manifests::collections::manifests::{
        package_dependency::item::PackageDependencyItem,
        source_dependency::item::SourceDependencyItem,
    };
    use crate::domain::packages::interface::ManifestSymbols as _;
    use crate::fixtures::projects::{read, request};
    use crate::inbound::use_cases::project::use_case::TypeScriptManifests;
    use ryo_language::{
        ByteSpan, FileId, Flag, Missing, NameText, ProjectFileRows, Relation, ReportText, Rows,
        SymbolTableService,
    };
    let trace = WorkerTrace::default();
    let project = crate::build_project(
        trace.clone(),
        crate::PackagesService::new(trace.clone(), SymbolTableService, crate::MergeDeclarations),
        |parts| crate::RowParts {
            packages: parts.packages,
            catalogs: Selected(trace.clone()),
            links: Selected(trace.clone()),
        },
    );
    let readers = project.ports.manifests.readers().clone();
    let project =
        ryo_language::link!(@project project, trace.clone(), TypeScriptManifests, readers);
    let files = &[
        ("app.ts", "import './lib'; import './missing';"),
        ("lib.ts", "export {};"),
        ("package.json", r#"{"dependencies":{"dep":"*"}}"#),
    ];
    let (packages, mut symbols) = read::<PackageDependencyItem<crate::QuietReaders>>(files);
    let [mut package] = packages.rows[..] else {
        panic!("one package dependency")
    };
    assert_eq!(package.exact, Flag::Lowered);
    package.exact = Flag::Raised;
    package.revision = SymbolTableService.intern(&mut symbols, NameText::from("selected"));
    let mut expected = ProjectFileRows::default();
    expected.write(package);
    let (sources, source_symbols) = read::<SourceDependencyItem<crate::QuietReaders>>(files);
    let [mut source] = sources.rows[..] else {
        panic!("one source dependency")
    };
    let written = crate::fixtures::projects::shown(&source_symbols, source.written);
    source.written = SymbolTableService.intern(&mut symbols, NameText::from(written.as_str()));
    source.span = ByteSpan {
        start: 42_u32.into(),
        end: 43_u32.into(),
    };
    Rows::<ryo_language::SourceDependencyRow>::partial_at(
        &mut expected,
        FileId::from(0_u32),
        ReportText::from("selected cause"),
        Missing::Any,
    );
    expected.write(source);
    let mut actual = ProjectFileRows::default();
    let _result = request(
        files,
        vec![Relation::PackageDependency, Relation::SourceDependency],
    )
    .with_request(|input| project.project(input, &mut symbols, &mut actual))
    .expect("linked dependencies");
    assert_eq!(actual, expected);
    let events = trace.0.lock().expect("trace lock");
    assert!(
        events.ends_with(&[
            ("PackageDependencyItem.read", true),
            ("Selected.catalog", true),
            ("Selected.catalog", false),
            ("PackageDependencyItem.read", false),
            ("SourceDependencyItem.read", true),
            ("Selected.link", true),
            ("Selected.link", false),
            ("SourceDependencyItem.read", false),
        ]),
        "{events:?}"
    );
}
