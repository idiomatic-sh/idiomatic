//! Unit tests for the public `ryo_typescript` factory and point vocabulary.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types::ScriptStretches;
use crate::fixtures::contract::{QuietKit, SampleText};
use crate::inbound::use_cases::walk::readers::fills::interface::EmbeddedReadersServicePort as _;
use crate::types::TypescriptPoint;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::Recognition;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;

use ryo_language::Function;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::SourceLocation;
use ryo_language::TreesServicePort as FileTrees;

use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;

use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::ProjectUse;

use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;

use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Quiet `Instruments` implementation for root entry tests.
#[derive(Clone, Copy, Debug, Default)]
struct RootQuietInstruments;

impl Instruments for RootQuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// A typed alternate registrar that retains the caller's storage and token policy.
struct CaptureRegistrar<T, S> {
    /// File storage.
    trees: T,
    /// Policy for token spellings.
    tokens: S,
}
impl<
    T: FileTrees,
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
> RegistrarServicePort for CaptureRegistrar<T, S>
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = S;
    fn symbol_table(&self) -> S {
        self.tokens.clone()
    }
}

type FieldEvents = Vec<(&'static str, bool)>;

/// Record vocabulary construction and the function reader selected by the worker.
#[derive(Clone, Default)]
struct WorkerTrace(Arc<Mutex<FieldEvents>>);

impl WorkerTrace {
    fn record(&self, point: &'static str, entering: bool) {
        if matches!(
            point,
            "language.vocabulary"
                | "OrderedFields.names"
                | "FunctionItem.fill"
                | "LineIndexer.line_starts"
                | "SourceLocationItem.fill"
        ) {
            self.0.lock().expect("trace lock").push((point, entering));
        }
    }

    fn assert_complete(&self) -> usize {
        let outer = "language.vocabulary";
        let inner = "OrderedFields.names";
        let recorded = std::mem::take(&mut *self.0.lock().expect("trace lock"));
        assert_eq!(
            recorded,
            [(outer, true), (inner, true), (inner, false), (outer, false)]
        );
        recorded.len()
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

/// Cases at the public provider boundary.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Measure the vocabulary on both registration paths.
    Vocabulary,
    /// Read the language name of the linked provider.
    Linked,
    /// Capture the registered walk and project.
    Registration,
    /// Check the distinct names of walk measurements.
    Points,
    /// Read the expected bundle and compare the parser oracle.
    Fixtures,
    /// Check both host formats against malformed bytes.
    MalformedHost,
    /// Observe the function reader on the worker recorder.
    Function,
    /// Observe the nested line index and fill measurements.
    Location,
}

/// Observable result after the finer checks inside each case.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// Language name published by the provider.
    Name(Cow<'static, str>),
    /// Recorder labels in recognition, syntax and finalization order.
    Points([&'static str; 3]),
    /// Number of observed names, registrations, differences, scripts or events.
    Count(usize),
}

const CASES: &[Case<Scenario, Answer, ()>] = &[
    Case {
        name: CaseName("both_registrars_record_field_names_inside_the_walk_vocabulary_span"),
        word: Word::Succeeds,
        input: || Scenario::Vocabulary,
        expect: Expect::Value(Answer::Count(8)),
    },
    Case {
        name: CaseName("linked_succeeds"),
        word: Word::Succeeds,
        input: || Scenario::Linked,
        expect: Expect::Value(Answer::Name(Cow::Borrowed("typescript"))),
    },
    Case {
        name: CaseName("register_delivers_typescript_walk"),
        word: Word::Succeeds,
        input: || Scenario::Registration,
        expect: Expect::Value(Answer::Count(1)),
    },
    Case {
        name: CaseName("typescript_point_maps_every_variant_to_distinct_point_name"),
        word: Word::Succeeds,
        input: || Scenario::Points,
        expect: Expect::Value(Answer::Points([
            "typescript.walk.recognize",
            "typescript.walk.syntax",
            "typescript.walk.finished",
        ])),
    },
    Case {
        name: CaseName("fixtures_bundle_covers_every_kind_and_reads_fixture_bytes"),
        word: Word::Succeeds,
        input: || Scenario::Fixtures,
        expect: Expect::Value(Answer::Count(0)),
    },
    Case {
        name: CaseName("an_invalid_host_stays_claimed_but_yields_no_partial_script"),
        word: Word::Succeeds,
        input: || Scenario::MalformedHost,
        expect: Expect::Value(Answer::Count(2)),
    },
    Case {
        name: CaseName("function_reader_uses_the_workers_recorder"),
        word: Word::Succeeds,
        input: || Scenario::Function,
        expect: Expect::Value(Answer::Count(2)),
    },
    Case {
        name: CaseName("line_index_uses_the_workers_recorder_inside_the_location_fill"),
        word: Word::Succeeds,
        input: || Scenario::Location,
        expect: Expect::Value(Answer::Count(4)),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |case| {
        Ok(match case {
            Scenario::Vocabulary => {
                both_registrars_record_field_names_inside_the_walk_vocabulary_span()
            }
            Scenario::Linked => linked_succeeds(),
            Scenario::Registration => register_delivers_typescript_walk(),
            Scenario::Points => typescript_point_maps_every_variant_to_distinct_point_name(),
            Scenario::Fixtures => fixtures_bundle_covers_every_kind_and_reads_fixture_bytes(),
            Scenario::MalformedHost => an_invalid_host_stays_claimed_but_yields_no_partial_script(),
            Scenario::Function => function_reader_uses_the_workers_recorder(),
            Scenario::Location => line_index_uses_the_workers_recorder_inside_the_location_fill(),
        })
    });
}

/// Measure the vocabulary on both registration paths.
fn both_registrars_record_field_names_inside_the_walk_vocabulary_span() -> Answer {
    let trace = WorkerTrace::default();
    let _connection = register(
        trace.clone(),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(
                wiring::table(trace.clone()),
                trace.clone(),
            ),
            ryo_provider_fixtures::trees(trace.clone()),
            trace.clone(),
        ),
    )
    .expect("link TypeScript");
    let linked = trace.assert_complete();
    let _name = register(trace.clone(), &alternate()).expect("register TypeScript");
    let registered = trace.assert_complete();
    Answer::Count(linked + registered)
}
/// Select independent token and tree policies for the test registrar.
fn alternate() -> impl RegistrarServicePort {
    CaptureRegistrar {
        tokens: ryo_language::author::concepts::token_words::factory::new(
            wiring::table(RootQuietInstruments),
            RootQuietInstruments,
        ),
        trees: ryo_provider_fixtures::trees(RootQuietInstruments),
    }
}
/// Read the language name of the linked provider.
fn linked_succeeds() -> Answer {
    let connection = crate::fixtures::contracts::linked().expect("factory::new must succeed");
    let name = connection.as_ref().identity.name.as_ref();
    assert_eq!(name, "typescript");
    Answer::Name(Cow::Owned(name.to_owned()))
}
/// Check registration and the selected walk's project usage.
fn register_delivers_typescript_walk() -> Answer {
    let registered =
        register(RootQuietInstruments, &alternate()).expect("factory::new must succeed");
    assert_eq!(registered.as_ref().identity.name.as_ref(), "typescript");
    assert_eq!(registered.as_ref().walk.uses_project(), ProjectUse::Ignores);
    Answer::Count(usize::from(
        registered.as_ref().identity.name.as_ref() == "typescript",
    ))
}
/// Check the distinct names of walk measurements.
fn typescript_point_maps_every_variant_to_distinct_point_name() -> Answer {
    let names = [
        PointName::from(TypescriptPoint::Recognize),
        PointName::from(TypescriptPoint::Syntax),
        PointName::from(TypescriptPoint::Finished),
    ];
    for (idx, first) in names.iter().enumerate() {
        for second in names.iter().skip(idx + 1_usize) {
            assert_ne!(
                first, second,
                "each TypescriptPoint must map to a distinct PointName"
            );
        }
    }
    Answer::Points(names.map(<&str>::from))
}

/// Read the expected bundle and compare the parser oracle.
fn fixtures_bundle_covers_every_kind_and_reads_fixture_bytes() -> Answer {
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
    if cfg!(bless) {
        assert_eq!(bundle.relations.len(), 0_usize);
    } else {
        let folders: BTreeSet<_> = bundle
            .relations
            .iter()
            .map(|entry| entry.relation)
            .collect();
        assert_eq!(
            folders.len(),
            bundle.relations.len(),
            "unique fixture folders"
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/relations");
        let pinned: BTreeSet<_> = std::fs::read_dir(root)
            .expect("fixture directory")
            .map(|entry| entry.expect("fixture entry"))
            .filter(|entry| entry.path().join("expected.rs").is_file())
            .map(|entry| {
                entry
                    .file_name()
                    .into_string()
                    .expect("fixture folder name")
            })
            .collect();
        assert_eq!(folders, pinned.iter().map(String::as_str).collect());
        for folder in ["syntax_tree", "embedded", "invocation"] {
            assert!(folders.contains(folder));
            let fixture = crate::fixtures::relations::named(folder);
            assert!(!fixture.rows.is_empty(), "{folder}");
        }
    }
    let walk = crate::fixtures::contracts::walk();
    assert_eq!(walk.uses_project(), ProjectUse::Ignores);
    let sample = "function sample(): number { return 1; }\n";
    let slice = crate::fixtures::contract::bytes_of(sample);
    assert_eq!(<&[u8]>::from(slice).len(), sample.len());
    assert_ne!(Word::Fails, Word::Rejects);
    let read = crate::fixtures::contracts::probe(QuietKit, QuietKit)
        .reading::<Function>(SourcePath::from("item.ts"), SampleText(sample))
        .expect("read function");
    assert_eq!(read.rows.len(), 1_usize);
    assert!(read.columns > 0_usize);
    let walked = crate::outbound::syntax::fixtures::library::walk()(sample);
    assert_ne!(walked.len(), 0_usize);
    let oracle = crate::outbound::syntax::fixtures::library::oracle();
    assert_eq!(oracle(sample, &[]).len(), 1);
    let diffs = oracle(sample, &read.rows);
    assert_eq!(diffs.len(), 0_usize);
    Answer::Count(diffs.len())
}

/// Check both host formats against malformed bytes.
fn an_invalid_host_stays_claimed_but_yields_no_partial_script() -> Answer {
    let readers = crate::fixtures::contracts::real_worker(RootQuietInstruments);
    let mut recognized = 0_usize;
    let malformed = ByteSlice::from(b"<script>let a;</script>\xff".as_slice());
    let mut blocks = ScriptStretches::default();
    for path in ["view.vue", "view.svelte"] {
        let claimed = SourcePath::from(path);
        assert_eq!(
            readers.stretches(
                claimed,
                ByteSlice::from(b"<script>let a;</script>".as_slice()),
                &mut blocks
            ),
            Recognition::Reads
        );
        assert_eq!(blocks.0.len(), 1);
        recognized += blocks.0.len();
        assert_eq!(
            readers.stretches(claimed, malformed, &mut blocks),
            Recognition::Reads
        );
        assert_eq!(blocks.0, []);
    }
    assert_eq!(
        readers.stretches(SourcePath::from("file.ts"), malformed, &mut blocks),
        Recognition::Declines
    );
    Answer::Count(recognized)
}

/// Observe the function reader on the worker recorder.
fn function_reader_uses_the_workers_recorder() -> Answer {
    let sample = "function sample(): number { return 1; }\n";
    let trace = WorkerTrace::default();
    let path = SourcePath::from("item.ts");
    let quiet = crate::fixtures::contracts::probe(QuietKit, QuietKit)
        .reading::<Function>(path, SampleText(sample))
        .expect("read function");
    assert_eq!(quiet.rows.len(), 1);
    let storage = WorkerTrace::default();
    let reader = crate::fixtures::contracts::probe(trace.clone(), storage.clone());
    let recorded = reader
        .reading::<Function>(path, SampleText(sample))
        .expect("read recorded function");
    assert_eq!(recorded, quiet);
    assert!(
        storage
            .0
            .lock()
            .expect("storage trace")
            .iter()
            .all(|(name, _)| *name != "FunctionItem.fill")
    );
    let calls: Vec<_> = trace
        .0
        .lock()
        .expect("trace lock")
        .iter()
        .copied()
        .filter(|(name, _)| *name == "FunctionItem.fill")
        .collect();
    assert_eq!(
        calls,
        [("FunctionItem.fill", true), ("FunctionItem.fill", false)]
    );
    Answer::Count(calls.len())
}

/// Observe the nested line index and fill measurements.
fn line_index_uses_the_workers_recorder_inside_the_location_fill() -> Answer {
    let worker = WorkerTrace::default();
    let storage = WorkerTrace::default();
    let reader = crate::fixtures::contracts::probe(worker.clone(), storage.clone());
    let path = SourcePath::from("lines.ts");
    let sample = "let x = 1;\r\nx++;";
    let recorded = reader
        .reading::<SourceLocation>(path, SampleText(sample))
        .expect("read source locations");
    let quiet = crate::fixtures::contracts::probe(QuietKit, QuietKit)
        .reading::<SourceLocation>(path, SampleText(sample))
        .expect("read quiet locations");
    assert_eq!(recorded, quiet);
    let fill = "SourceLocationItem.fill";
    let lines = "LineIndexer.line_starts";
    let selected = |trace: &WorkerTrace| {
        trace
            .0
            .lock()
            .expect("trace lock")
            .iter()
            .copied()
            .filter(|(name, _)| *name == fill || *name == lines)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        selected(&worker),
        [(fill, true), (lines, true), (lines, false), (fill, false)]
    );
    assert_eq!(selected(&storage), Vec::<(&str, bool)>::new());
    Answer::Count(selected(&worker).len())
}

/// Register on the caller's actual tree store and recorder.
fn register<I, R>(
    kit: I,
    registrar: &R,
) -> Result<
    LanguageConnection<impl NumberedServicePort + use<I, R>, impl LinkedServicePort + use<I, R>>,
    FixedNamesError,
>
where
    I: Instruments,
    R: RegistrarServicePort,
{
    let project_kit = kit.clone();
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(project_kit.clone()),
        context: ryo_language::author::concepts::project_context::factory::new(project_kit.clone()),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(kit.clone());

    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(registrar.trees()).clone();
    let selected =
        ryo_language::factory::new(kit.clone(), dependencies, move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer.clone()),
            source: wiring::source(observer.clone()),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer.clone(),
                words.clone(),
                ryo_provider_fixtures::cells(observer.clone()),
            ),
            relations: FlowRoles {
                keys: ryo_language::author::concepts::keys::factory::new(observer.clone()),
                flow_source: wiring::source(observer.clone()),
                decoded: ryo_language::author::concepts::decoded::factory::new(observer.clone()),
                flow_words: ryo_language::author::concepts::flow::factory::new(observer.clone()),
                terms: ryo_provider_fixtures::terms(observer.clone()),
            },
        });
    crate::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit.clone()),
        ryo_provider_fixtures::catalog(kit.clone()),
        ryo_provider_fixtures::description(kit),
        registrar,
    )
}
#[cfg(test)]
#[path = "../tests/support/provider/factory.rs"]
pub(crate) mod wiring;

#[cfg(test)]
#[path = "../tests/support/provider/fixtures.rs"]
pub(crate) mod observe;
