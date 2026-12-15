//! Unit tests for the public `ryo_python` factory and point vocabulary.

use crate::fixtures::contract::QuietKit;
use crate::settings::{PythonTargetVersion, Settings};
use crate::types::PythonPoint;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, MeasurementCount, NumberedWalk,
    OutcomeName, PointName, ProjectUse, WalkEngine as _, WalkFactoryServicePort,
};

/// Quiet `Instruments` implementation for root entry tests.
#[derive(Clone, Copy, Debug, Default)]
struct QuietInstruments;

impl Instruments for QuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Capturing `LanguageRegistration` for default and custom parser settings.
struct CapturingRegistrar<T> {
    /// File storage selected for this provider.
    trees: T,
    /// Registered language names in call order.
    names: Vec<LanguageName>,
    /// Project usage flag observed from each registered walk.
    project_uses: Vec<ProjectUse>,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P, T> = (
    &'a mut CapturingRegistrar<T>,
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

impl<I: Instruments, T: ryo_language::FileTrees> LanguageRegistration<I> for CapturingRegistrar<T> {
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

#[test]
fn ordinary_registration_accepts_default_and_custom_settings() {
    let default_connection = crate::factory::new(
        QuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietInstruments).files(),
            context: ryo_language::factory::new(QuietInstruments).context(),
        },
        ryo_language::testing::dictionaries::factory::new(QuietInstruments),
        &mut ryo_language::OrdinaryRegistration(
            ryo_language::SymbolTableService,
            ryo_language::testing::trees::factory::new(QuietInstruments),
        ),
        Settings::default(),
    )
    .expect("default factory::new must succeed");
    assert_eq!(default_connection.name().as_ref(), "python");

    let settings = Settings::new(PythonTargetVersion::Py312);
    let custom_connection = crate::factory::new(
        QuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietInstruments).files(),
            context: ryo_language::factory::new(QuietInstruments).context(),
        },
        ryo_language::testing::dictionaries::factory::new(QuietInstruments),
        &mut ryo_language::OrdinaryRegistration(
            ryo_language::SymbolTableService,
            ryo_language::testing::trees::factory::new(QuietInstruments),
        ),
        settings,
    )
    .expect("factory::new with Py312 must succeed");
    assert_eq!(custom_connection.name().as_ref(), "python");
}

#[test]
fn custom_registrar_receives_project_reads_for_both_settings() {
    let mut registrar = CapturingRegistrar {
        trees: ryo_language::testing::trees::factory::new(QuietInstruments),
        names: Vec::new(),
        project_uses: Vec::new(),
    };
    let default_name = crate::factory::new(
        QuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietInstruments).files(),
            context: ryo_language::factory::new(QuietInstruments).context(),
        },
        ryo_language::testing::dictionaries::factory::new(QuietInstruments),
        &mut registrar,
        Settings::default(),
    )
    .expect("factory::new must succeed");
    assert_eq!(default_name.as_ref(), "python");

    let settings = Settings::new(PythonTargetVersion::Py310);
    let custom_name = crate::factory::new(
        QuietInstruments,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietInstruments).files(),
            context: ryo_language::factory::new(QuietInstruments).context(),
        },
        ryo_language::testing::dictionaries::factory::new(QuietInstruments),
        &mut registrar,
        settings,
    )
    .expect("factory::new with Py310 must succeed");
    assert_eq!(custom_name.as_ref(), "python");

    assert_eq!(registrar.names.len(), 2_usize);
    assert_eq!(
        registrar.project_uses,
        vec![ProjectUse::Reads, ProjectUse::Reads]
    );
}

#[test]
fn python_point_maps_every_variant_to_point_name() {
    let names = [
        PointName::from(PythonPoint::WalkSyntax),
        PointName::from(PythonPoint::WalkFinished),
        PointName::from(PythonPoint::WalkModel),
        PointName::from(PythonPoint::ProjectManifest),
        PointName::from(PythonPoint::ProjectContext),
    ];
    for (idx, first) in names.iter().enumerate() {
        for second in names.iter().skip(idx + 1_usize) {
            assert_ne!(
                first, second,
                "each PythonPoint must map to a distinct PointName"
            );
        }
    }
}

#[test]
fn fixtures_bundle_covers_every_kind_and_reads_fixture_bytes() {
    let bundle = crate::fixtures::expected();
    assert!(
        !bundle.kinds.is_empty(),
        "Python fixture bundle must list every syntax kind"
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
    #[cfg(not(bless))]
    {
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
        assert!(folders.contains("syntax_tree"));
    }
    #[cfg(bless)]
    assert_eq!(bundle.relations.len(), 0_usize);
    assert!(bundle.manifests.is_empty());
    assert!(bundle.unfilled.is_empty());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/semantics/unsupported.py");
    let raw = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    assert_ne!(raw.len(), 0_usize);
    let text = String::from_utf8_lossy(&raw);
    let slice = crate::fixtures::contract::bytes_of(text.as_ref());
    assert_eq!(<&[u8]>::from(slice).len(), raw.len());
    assert_ne!(crate::cases::Word::Fails, crate::cases::Word::Rejects);
    let read = crate::fixtures::contracts::probe(QuietKit, QuietKit)
        .reading::<ryo_language::Function>("item.py", "def sample():\n    return 1\n");
    assert_eq!(read.rows.len(), 1_usize);
    assert_eq!(read.rows.first().map(Vec::len), Some(4_usize));
    let walked = crate::outbound::syntax::fixtures::library::walk()("x = 1\n");
    assert_ne!(walked.len(), 0_usize);
    let diffs = crate::outbound::syntax::fixtures::library::oracle()("x = 1\n");
    assert_eq!(diffs.len(), 0_usize);
}
