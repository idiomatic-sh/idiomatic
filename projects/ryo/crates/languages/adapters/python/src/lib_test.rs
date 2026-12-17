//! Unit tests for the public `ryo_python` factory and point vocabulary.
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contract::{Sample, SelectedFixture};
use crate::settings::{PythonTargetVersion, Settings};
use crate::types::PythonPoint;
use ryo_language::Function;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::ProjectUse;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort as LanguageRegistration;
use ryo_replay::PointProbe;
use std::cell::Cell;
#[cfg(not(bless))]
use std::collections::BTreeSet;
use std::path::Path;

use crate::fixtures::contracts;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;

#[cfg(test)]
#[path = "../tests/support/provider/fixtures.rs"]
pub(crate) mod observe;

/// Track selection by a custom registrar across multiple target versions.
struct CapturingRegistrar<T, S> {
    trees: T,
    table: S,
    selected: Cell<usize>,
}
impl<
    T: FileTrees,
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
> LanguageRegistration for CapturingRegistrar<T, S>
{
    type Trees = T;
    type Table = S;
    fn trees(&self) -> &T {
        &self.trees
    }
    fn symbol_table(&self) -> S {
        self.selected.set(self.selected.get() + 1);
        self.table.clone()
    }
}

fn ordinary_registration_accepts_default_and_custom_settings() -> Result<(), FixedNamesError> {
    for settings in [
        Settings::default(),
        Settings::new(PythonTargetVersion::Py312),
    ] {
        let language =
            contracts::linked(QuietKit, QuietKit, settings, &contracts::ordinary(QuietKit))?;
        assert_eq!(language.as_ref().identity.name.as_ref(), "python");
    }

    Ok(())
}

fn custom_registrar_receives_project_reads_for_both_settings() -> Result<(), FixedNamesError> {
    let registrar = CapturingRegistrar {
        trees: ryo_provider_fixtures::trees(QuietKit),
        table: ryo_language::author::concepts::token_words::factory::new(
            contracts::table(QuietKit),
            QuietKit,
        ),
        selected: Cell::new(0),
    };
    for settings in [
        Settings::default(),
        Settings::new(PythonTargetVersion::Py310),
    ] {
        let before = registrar.selected.get();
        let language = contracts::linked(QuietKit, QuietKit, settings, &registrar)?;
        assert_eq!(language.as_ref().identity.name.as_ref(), "python");
        assert_eq!(language.as_ref().walk.uses_project(), ProjectUse::Reads);
        assert!(registrar.selected.get() > before);
    }

    Ok(())
}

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
            Sample::Node(_) | Sample::Token(_) | Sample::Unread(_)
        ));
    }
    #[cfg(not(bless))]
    {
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
        assert!(folders.contains("syntax_tree"));
    }
    #[cfg(bless)]
    assert_eq!(bundle.relations.len(), 0_usize);
    assert!(bundle.manifests.is_empty());
    assert!(bundle.unfilled.is_empty());
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/semantics/unsupported.py");
    let raw = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    assert_ne!(raw.len(), 0_usize);
    let text = String::from_utf8_lossy(&raw);
    let slice = crate::fixtures::contract::bytes_of(text.as_ref());
    assert_eq!(<&[u8]>::from(slice).len(), raw.len());
    assert_ne!(Word::Fails, Word::Rejects);
    let point = PointProbe::new("python.walk.syntax");
    let worker = contracts::probe(point.worker(), point.storage());
    let read = point
        .verify_once(|| worker.reading::<Function>("item.py", "def sample():\n    return 1\n"))
        .expect("one syntax walk on the worker kit");
    assert_eq!(read.rows.len(), 1_usize);
    assert_eq!(read.rows.first().map(Vec::len), Some(4_usize));
    let walked = crate::outbound::syntax::fixtures::library::walk()("x = 1\n");
    assert_ne!(walked.len(), 0_usize);
    let dump = include_str!("../tests/fixtures/standard/function.ast");
    let source = include_str!("../tests/fixtures/relations/function/input.py");
    let mut functions =
        contracts::probe(QuietKit, QuietKit).reading::<Function>("function/input.py", source);
    let oracle = crate::outbound::syntax::fixtures::library::oracle();
    // The node table groups decorated functions by node kind. Compare the CPython
    // preorder against source order, preserving duplicates and nested definitions.
    functions
        .rows
        .sort_by(|left, right| left.last().cmp(&right.last()));
    let diffs = oracle(dump, &functions.rows);
    functions.rows.reverse();
    assert_ne!(oracle(dump, &functions.rows).len(), 0_usize);
    assert!(diffs.is_empty(), "{diffs:?}");
}

fn malformed_and_unsupported_declarations_fail_without_a_default() {
    for text in [
        "# parse_options: not-json\nx = 1\n",
        "# parse_options: []\nx = 1\n",
        "# parse_options: {\"target-version\":\"3.13\",\"target-version\":\"3.14\"}\n",
        "# parse_options: {\"target-version\": null}\n",
        "# parse_options: {\"target-version\": 313}\n",
        "# parse_options: {\"target-version\": \"9.9\"}\n",
        "# parse_options {\"target-version\": \"3.13\"}\n",
        "# parse_options: {}\n# parse_options: {}\n",
    ] {
        let Err(err) = crate::fixtures::select(text, QuietKit) else {
            panic!("malformed parse_options must be rejected: {text}");
        };
        assert!(
            !err.is_empty(),
            "rejection must carry a diagnostic for {text}"
        );
    }
    for text in ["x = 1\n", "# parse_options: {}\nx = 1\n"] {
        assert!(
            matches!(
                crate::fixtures::select(text, QuietKit),
                Ok(SelectedFixture::Inherit)
            ),
            "absent target must return Inherit for {text:?}"
        );
    }
}

fn every_pinned_target_has_an_explicit_configuration() {
    for minor in 7_u8..=15_u8 {
        let source = format!("# parse_options: {{\"target-version\": \"3.{minor}\"}}\n");
        match crate::fixtures::select(&source, QuietKit) {
            Ok(SelectedFixture::Configured(selected)) => {
                assert_eq!(
                    <&str>::from(selected.language.as_ref().walk.configuration_identity()),
                    format!("python-target=3.{minor}")
                );
            }
            Ok(SelectedFixture::Inherit) => {
                panic!("expected explicit target for 3.{minor}")
            }
            Err(error) => panic!("expected valid target for 3.{minor}, got {error}"),
        }
    }
}

#[derive(Clone, Copy)]
enum Input {
    Ordinary,
    Custom,
    Names,
    Fixtures,
    InvalidSettings,
    TargetVersions,
}
type Value = ();
type Failure = FixedNamesError;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("ordinary_registration_accepts_default_and_custom_settings"),
        word: Word::Succeeds,
        input: || Input::Ordinary,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("custom_registrar_receives_project_reads_for_both_settings"),
        word: Word::Succeeds,
        input: || Input::Custom,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("python_point_maps_every_variant_to_point_name"),
        word: Word::Succeeds,
        input: || Input::Names,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("fixtures_bundle_covers_every_kind_and_reads_fixture_bytes"),
        word: Word::Succeeds,
        input: || Input::Fixtures,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("malformed_and_unsupported_declarations_fail_without_a_default"),
        word: Word::Succeeds,
        input: || Input::InvalidSettings,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("every_pinned_target_has_an_explicit_configuration"),
        word: Word::Succeeds,
        input: || Input::TargetVersions,
        expect: Expect::Value(()),
    },
];
fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Ordinary => ordinary_registration_accepts_default_and_custom_settings()?,
        Input::Custom => custom_registrar_receives_project_reads_for_both_settings()?,
        Input::Names => python_point_maps_every_variant_to_point_name(),
        Input::Fixtures => fixtures_bundle_covers_every_kind_and_reads_fixture_bytes(),
        Input::InvalidSettings => malformed_and_unsupported_declarations_fail_without_a_default(),
        Input::TargetVersions => every_pinned_target_has_an_explicit_configuration(),
    }
    Ok(())
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
