//! The `Pipfile`'s cases: each table gives its kind, a table form its marker and its directory.
use super::super::factory;
use super::PackageTableSchema;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::fixtures::shown;
use crate::outbound::manifest_reading::fixtures::shown::Files;
use crate::{cases, selects};

/// The manifests of a case: the first is read.
type Input = Files;
/// What it declares, as one line.
type Value = &'static str;
type Failure = ManifestReadingError;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("packages_are_normal_and_dev_packages_are_dev"),
        word: Word::Succeeds,
        input: || {
            &[(
                "Pipfile",
                "[[source]]\nurl = \"https://pypi.org/simple\"\n[packages]\nrequests = \"*\"\nflask = {version = \">=2\", extras = [\"async\"]}\n[dev-packages]\npytest = \"*\"\n[requires]\npython_version = \"3.12\"\n",
            )]
        },
        expect: Expect::Value(
            " |  |  |  | flask Normal Required <>=2>, requests Normal Required <*>, pytest Dev Required <*>",
        ),
    },
    Case {
        name: CaseName("a_table_form_gives_its_marker_and_its_directory"),
        word: Word::Succeeds,
        input: || {
            &[(
                "apps/Pipfile",
                "[packages]\nlib = {path = \"../libs/lib\", editable = true}\nwin = {version = \"*\", markers = \"sys_platform == 'win32'\"}\n",
            )]
        },
        expect: Expect::Value(
            " |  |  |  | lib Normal Required @libs/lib Path, win ; sys_platform == 'win32' Normal Required <*>",
        ),
    },
    Case {
        name: CaseName("a_pipfile_with_no_package_tables_declares_nothing"),
        word: Word::Succeeds,
        input: || &[("Pipfile", "[requires]\npython_version = \"3.12\"\n")],
        expect: Expect::Value(" |  |  |  | "),
    },
    Case {
        name: CaseName(
            "a_package_says_its_registry_its_path_its_git_repository_at_its_ref_or_its_url",
        ),
        word: Word::Succeeds,
        input: || {
            &[(
                "Pipfile",
                "[packages]\na = \"*\"\nb = { path = \"libs/b\" }\nc = { git = \"https://example.com/c.git\", ref = \"v3\" }\nd = { file = \"https://example.com/d.whl\" }\n",
            )]
        },
        expect: Expect::Value(
            " |  |  |  | a Normal Required <*>, b Normal Required @libs/b Path, c Normal Required Git rev=v3, d Normal Required Url",
        ),
    },
    Case {
        name: CaseName("a_malformed_package_table_is_refused_rather_than_defaulted"),
        word: Word::Refuses,
        input: || &[("Pipfile", "[packages]\nfoo = { git = 1 }\n")],
        expect: Expect::PythonManifestRefusal(
            |error| selects!(error, ManifestReadingError::Unreadable { reason } if reason.as_ref().contains("foo")),
        ),
    },
];

fn subject(files: Input) -> Result<Value, Failure> {
    shown::declared_by(
        |_| factory::new(contract::requirement_ports(), QuietKit),
        files,
    )
    .map(|line| &*Box::leak(line.into_boxed_str()))
}

#[test]
fn succeeds() {
    let package: PackageTableSchema =
        toml::from_str("git = 'https://example.org/demo.git'\nref = 'v2'\nversion = '==2.*'")
            .expect("a Pipfile table can select a git ref and constrain its version");
    assert_eq!(package.revision, Some(super::PipenvTextSchema("v2".into())));
    assert_eq!(
        package
            .version
            .map(crate::domain::packages::types::Specifier::from),
        Some(crate::domain::packages::types::Specifier("==2.*".into()))
    );
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
