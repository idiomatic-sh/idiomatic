//! Unit tests for the public `ryo_typescript` crate root entrypoints and point vocabulary.

use crate::types::TypescriptPoint;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, MeasurementCount, NumberedWalk,
    OutcomeName, PointName, ProjectUse, WalkEngine as _,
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
struct WorkerTrace(std::sync::Arc<std::sync::Mutex<WorkerEvents>>);

impl WorkerTrace {
    fn record(&self, point: &'static str, entering: bool) {
        if matches!(
            point,
            "language.vocabulary"
                | "OrderedFields.names"
                | "ryo_typescript::domain::name_facts::service::NameWriter.parameter_rows"
                | "ryo_typescript::domain::name_facts::service::NameWriter.annotates_rows"
                | "ryo_typescript::domain::name_facts::service::NameWriter.inherits_rows"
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
        let name = if full.starts_with("ryo_typescript::domain::name_facts::service::") {
            full
        } else {
            full.rsplit_once("::").map_or(full, |(_, name)| name)
        };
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
fn name_rows_record_on_the_linked_worker() {
    use crate::fixtures::contract::ColumnSink;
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
                b"class Child extends Base {} function id(value: string) {return value;}"
                    .as_slice(),
            ),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    reader
        .visit(request, &mut tree, &mut symbols, &mut |file, _| {
            for relation in [Relation::Parameter, Relation::Annotates, Relation::Inherits] {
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
            (
                "ryo_typescript::domain::name_facts::service::NameWriter.parameter_rows",
                true
            ),
            (
                "ryo_typescript::domain::name_facts::service::NameWriter.parameter_rows",
                false
            ),
            (
                "ryo_typescript::domain::name_facts::service::NameWriter.annotates_rows",
                true
            ),
            (
                "ryo_typescript::domain::name_facts::service::NameWriter.annotates_rows",
                false
            ),
            (
                "ryo_typescript::domain::name_facts::service::NameWriter.inherits_rows",
                true
            ),
            (
                "ryo_typescript::domain::name_facts::service::NameWriter.inherits_rows",
                false
            ),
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
