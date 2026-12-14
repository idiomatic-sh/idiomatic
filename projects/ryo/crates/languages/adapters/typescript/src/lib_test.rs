//! Unit tests for the public `ryo_typescript` factory and point vocabulary.

use crate::fixtures::contract::QuietKit;
use crate::types::TypescriptPoint;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, MeasurementCount, NumberedWalk,
    OutcomeName, PointName, ProjectUse, WalkEngine as _, WalkFactoryServicePort,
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

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P> = (
    &'a mut RootCapturingRegistrar,
    LanguageName,
    LanguageBuild,
    W,
    P,
);

/// Retain the concrete walk and project together with the test registrar.
struct PendingRegistration<'a, W, P>(RegistrationInputs<'a, W, P>);

impl<'a, W, P> From<RegistrationInputs<'a, W, P>> for PendingRegistration<'a, W, P> {
    fn from(inputs: RegistrationInputs<'a, W, P>) -> Self {
        Self(inputs)
    }
}

impl<I: Instruments> LanguageRegistration<I> for RootCapturingRegistrar {
    type Table = ryo_language::SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        ryo_language::SymbolTableService
    }
    type Registered = LanguageName;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, ryo_language::SymbolTableService>, P>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D> ryo_language::RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, ryo_language::SymbolTableService>, P>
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
fn both_registrars_record_field_names_inside_the_walk_vocabulary_span() {
    let trace = WorkerTrace::default();
    let _connection = crate::factory::new(
        trace.clone(),
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(trace.clone()).files(),
            context: ryo_language::factory::new(trace.clone()).context(),
        },
        ryo_language::DictionaryFactory::new(trace.clone()),
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
    .expect("link TypeScript");
    trace.assert_complete();
    let _name = crate::factory::new(
        trace.clone(),
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(trace.clone()).files(),
            context: ryo_language::factory::new(trace.clone()).context(),
        },
        ryo_language::DictionaryFactory::new(trace.clone()),
        &mut RootCapturingRegistrar::default(),
    )
    .expect("register TypeScript");
    trace.assert_complete();
}

#[test]
fn linked_succeeds() {
    let connection = crate::factory::new(
        RootQuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(RootQuietInstruments).files(),
            context: ryo_language::factory::new(RootQuietInstruments).context(),
        },
        ryo_language::DictionaryFactory::new(RootQuietInstruments),
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
    .expect("factory::new must succeed");
    assert_eq!(connection.name().as_ref(), "typescript");
}

#[test]
fn register_delivers_typescript_walk() {
    let mut registrar = RootCapturingRegistrar::default();
    let registered = crate::factory::new(
        RootQuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(RootQuietInstruments).files(),
            context: ryo_language::factory::new(RootQuietInstruments).context(),
        },
        ryo_language::DictionaryFactory::new(RootQuietInstruments),
        &mut registrar,
    )
    .expect("factory::new must succeed");
    assert_eq!(registered.as_ref(), "typescript");
    assert_eq!(registrar.names.len(), 1_usize);
    assert_eq!(registrar.project_uses, vec![ProjectUse::Ignores]);
}

#[test]
fn typescript_point_maps_every_variant_to_distinct_point_name() {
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
}

#[test]
fn fixtures_bundle_covers_every_kind_and_reads_fixture_bytes() {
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
    assert_ne!(crate::cases::Word::Fails, crate::cases::Word::Rejects);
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
}

#[test]
fn an_invalid_host_stays_claimed_but_yields_no_partial_script() {
    use crate::inbound::use_cases::walk::use_case::EmbeddedReaders as _;
    use ryo_language::{ByteSlice, SourcePath};
    let readers = crate::factory::TypeScriptEmbeddedReaders {
        vue: crate::outbound::embedded::factory::vue(RootQuietInstruments),
        svelte: crate::outbound::embedded::factory::svelte(RootQuietInstruments),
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

#[test]
fn function_reader_uses_the_workers_recorder() {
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
}

#[test]
fn line_index_uses_the_workers_recorder_inside_the_location_fill() {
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
}
