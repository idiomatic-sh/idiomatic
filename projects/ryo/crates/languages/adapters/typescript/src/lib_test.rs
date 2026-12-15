//! Unit tests for the public `ryo_typescript` factory and point vocabulary.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::types::TypescriptPoint;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, MeasurementCount, NumberedWalk,
    OutcomeName, PointName, ProjectUse, WalkEngine as _, WalkFactoryServicePort,
};
use std::borrow::Cow;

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
struct RootCapturingRegistrar<T> {
    /// File storage selected for this provider.
    trees: T,
    /// Registered language names in call order.
    names: Vec<LanguageName>,
    /// Project usage flag observed from each registered walk.
    project_uses: Vec<ProjectUse>,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P, T> = (
    &'a mut RootCapturingRegistrar<T>,
    LanguageName,
    LanguageBuild,
    W,
    P,
);

/// Retain the concrete walk and project together with the test registrar.
struct PendingRegistration<'a, W, P, T>(RegistrationInputs<'a, W, P, T>);

impl<'a, W, P, T> From<RegistrationInputs<'a, W, P, T>> for PendingRegistration<'a, W, P, T> {
    fn from(inputs: RegistrationInputs<'a, W, P, T>) -> Self {
        Self(inputs)
    }
}

impl<I: Instruments, T: ryo_language::FileTrees> LanguageRegistration<I>
    for RootCapturingRegistrar<T>
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = ryo_language::SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        ryo_language::SymbolTableService
    }
    type Registered = LanguageName;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, ryo_language::SymbolTableService, T>, P, T>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D, T: ryo_language::FileTrees> ryo_language::RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, ryo_language::SymbolTableService, T>, P, T>
where
    F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_language::Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageName;

    fn register(self) -> Self::Registered {
        let (registrar, name, _build, walk, _project) = self.0;
        registrar.names.push(name.clone());
        registrar.project_uses.push(walk.uses_project());
        name
    }
}

type FieldEvents = Vec<(&'static str, bool)>;

/// Record vocabulary construction and the function reader selected by the worker.
#[derive(Clone, Default)]
struct WorkerTrace(std::sync::Arc<std::sync::Mutex<FieldEvents>>);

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
    run(CASES, Word::Succeeds, |case| {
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
    let _connection = crate::factory::new(
        trace.clone(),
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(trace.clone()).files(),
            context: ryo_language::factory::new(trace.clone()).context(),
        },
        ryo_language::testing::dictionaries::factory::new(trace.clone()),
        &mut ryo_language::OrdinaryRegistration(
            ryo_language::SymbolTableService,
            ryo_language::testing::trees::factory::new(trace.clone()),
        ),
    )
    .expect("link TypeScript");
    let linked = trace.assert_complete();
    let _name = crate::factory::new(
        trace.clone(),
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(trace.clone()).files(),
            context: ryo_language::factory::new(trace.clone()).context(),
        },
        ryo_language::testing::dictionaries::factory::new(trace.clone()),
        &mut RootCapturingRegistrar {
            trees: ryo_language::testing::trees::factory::new(RootQuietInstruments),
            names: Vec::new(),
            project_uses: Vec::new(),
        },
    )
    .expect("register TypeScript");
    let registered = trace.assert_complete();
    Answer::Count(linked + registered)
}

/// Read the language name of the linked provider.
fn linked_succeeds() -> Answer {
    let connection = crate::factory::new(
        RootQuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(RootQuietInstruments).files(),
            context: ryo_language::factory::new(RootQuietInstruments).context(),
        },
        ryo_language::testing::dictionaries::factory::new(RootQuietInstruments),
        &mut ryo_language::OrdinaryRegistration(
            ryo_language::SymbolTableService,
            ryo_language::testing::trees::factory::new(RootQuietInstruments),
        ),
    )
    .expect("factory::new must succeed");
    assert_eq!(connection.name().as_ref(), "typescript");
    Answer::Name(Cow::Owned(connection.name().as_ref().to_owned()))
}

/// Capture the registered walk and project.
fn register_delivers_typescript_walk() -> Answer {
    let mut registrar = RootCapturingRegistrar {
        trees: ryo_language::testing::trees::factory::new(RootQuietInstruments),
        names: Vec::new(),
        project_uses: Vec::new(),
    };
    let registered = crate::factory::new(
        RootQuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(RootQuietInstruments).files(),
            context: ryo_language::factory::new(RootQuietInstruments).context(),
        },
        ryo_language::testing::dictionaries::factory::new(RootQuietInstruments),
        &mut registrar,
    )
    .expect("factory::new must succeed");
    assert_eq!(registered.as_ref(), "typescript");
    assert_eq!(registrar.names.len(), 1_usize);
    assert_eq!(registrar.project_uses, vec![ProjectUse::Ignores]);
    Answer::Count(registrar.names.len())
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
    use ryo_language::walk::interface::WalkProviderServicePort as _;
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
        let folders: std::collections::BTreeSet<_> = bundle
            .relations
            .iter()
            .map(|entry| entry.relation)
            .collect();
        assert_eq!(
            folders.len(),
            bundle.relations.len(),
            "unique fixture folders"
        );
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/relations");
        let pinned: std::collections::BTreeSet<_> = std::fs::read_dir(root)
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
        .reading::<ryo_language::Function>(
            ryo_language::SourcePath::from("item.ts"),
            crate::fixtures::contract::SampleText(sample),
        )
        .expect("read function");
    assert_eq!(read.rows.len(), 1_usize);
    assert!(read.columns > 0_usize);
    let walked = crate::outbound::syntax::fixtures::library::walk()(sample);
    assert_ne!(walked.len(), 0_usize);
    let diffs = crate::outbound::syntax::fixtures::library::oracle()(sample);
    assert_eq!(diffs.len(), 0_usize);
    Answer::Count(diffs.len())
}

/// Check both host formats against malformed bytes.
fn an_invalid_host_stays_claimed_but_yields_no_partial_script() -> Answer {
    use crate::inbound::use_cases::walk::use_case::EmbeddedReadersServicePort as _;
    use ryo_language::{ByteSlice, SourcePath};
    let readers = crate::factory::build_worker(
        RootQuietInstruments,
        ryo_language::testing::dictionaries::factory::new(RootQuietInstruments),
        crate::domain::language::factory::new(RootQuietInstruments),
        crate::factory::tree_readers(
            RootQuietInstruments,
            ryo_language::testing::dictionaries::factory::new(RootQuietInstruments),
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                RootQuietInstruments,
            ))
            .clone(),
        ),
    );
    let mut recognized = 0_usize;
    let malformed = ByteSlice::from(b"<script>let a;</script>\xff".as_slice());
    let mut blocks = Vec::new();
    for path in ["view.vue", "view.svelte"] {
        let claimed = SourcePath::from(path);
        assert_eq!(
            readers.stretches(
                claimed,
                ByteSlice::from(b"<script>let a;</script>".as_slice()),
                &mut blocks
            ),
            ryo_language::Recognition::Reads
        );
        assert_eq!(blocks.len(), 1);
        recognized += blocks.len();
        assert_eq!(
            readers.stretches(claimed, malformed, &mut blocks),
            ryo_language::Recognition::Reads
        );
        assert_eq!(blocks, []);
    }
    assert_eq!(
        readers.stretches(SourcePath::from("file.ts"), malformed, &mut blocks),
        ryo_language::Recognition::Declines
    );
    Answer::Count(recognized)
}

/// Observe the function reader on the worker recorder.
fn function_reader_uses_the_workers_recorder() -> Answer {
    use crate::fixtures::contract::SampleText;
    use ryo_language::Function;

    let sample = "function sample(): number { return 1; }\n";
    let trace = WorkerTrace::default();
    let path = ryo_language::SourcePath::from("item.ts");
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
    use crate::fixtures::contract::SampleText;
    let worker = WorkerTrace::default();
    let storage = WorkerTrace::default();
    let reader = crate::fixtures::contracts::probe(worker.clone(), storage.clone());
    let path = ryo_language::SourcePath::from("lines.ts");
    let sample = "let x = 1;\r\nx++;";
    let recorded = reader
        .reading::<ryo_language::SourceLocation>(path, SampleText(sample))
        .expect("read source locations");
    let quiet = crate::fixtures::contracts::probe(QuietKit, QuietKit)
        .reading::<ryo_language::SourceLocation>(path, SampleText(sample))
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
