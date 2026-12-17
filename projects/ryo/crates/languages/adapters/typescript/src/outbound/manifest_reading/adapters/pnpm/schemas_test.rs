//! YAML workspace shape validation, member globs and catalogs.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{Binding, Declared, Directory, Spec};
use crate::domain::requirements::interface::RequirementsServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::DependencyKind;
use ryo_language::Optionality;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;

type Input = &'static str;
/// Members, default catalog entries, named catalogs, and where each default entry says its package comes from.
type Value = (usize, usize, usize, &'static str);
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("packages_globs_select_members_and_negation_excludes"),
        word: Word::Succeeds,
        input: || "packages:\n  - 'packages/*'\n  - '!packages/skip'\n",
        expect: Expect::Value((1, 0, 0, "")),
    },
    Case {
        name: CaseName("default_and_named_catalogs_are_read"),
        word: Word::Succeeds,
        input: || "catalog:\n  react: ^19.0.0\ncatalogs:\n  legacy:\n    react: ^17.0.0\n    jest: 29.0.0\n",
        expect: Expect::Value((0, 1, 1, "Registry")),
    },
    Case {
        name: CaseName("an_empty_file_declares_nothing"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value((0, 0, 0, "")),
    },
    Case {
        name: CaseName("a_catalog_entry_says_its_registry_its_path_or_its_git_repository"),
        word: Word::Succeeds,
        input: || "catalog:\n  a: ^1.0.0\n  b: file:../b\n  c: git+https://example.com/c.git\n",
        expect: Expect::Value((0, 3, 0, "Registry Path Git")),
    },
    Case {
        name: CaseName("a_catalog_version_must_be_a_string"),
        word: Word::Refuses,
        input: || "catalog:\n  react:\n    - 19\n",
        expect: Expect::Error(()),
    },
    Case {
        name: CaseName("malformed_yaml_is_refused"),
        word: Word::Refuses,
        input: || "packages: [\n",
        expect: Expect::Error(()),
    },
];
fn subject(text: Input) -> Result<Value, Failure> {
    let declared = super::super::factory::new(
        QuietKit,
        crate::fixtures::contracts::packages(),
        crate::fixtures::contracts::catalogs(),
    )
    .declared(ManifestRequest {
        manifest: &ManifestFile {
            path: FilePath::from("pnpm-workspace.yaml".to_owned()),
            text: ManifestText::from(text.to_owned()),
        },
        candidates: &[
            FilePath::from("packages/core/package.json".to_owned()),
            FilePath::from("packages/skip/package.json".to_owned()),
            FilePath::from("other/package.json".to_owned()),
            FilePath::from("packages/core/tsconfig.json".to_owned()),
        ],
    })
    .map_err(|error| match error {
        ManifestReadingError::Unreadable(_message) => (),
    })?;
    Ok((
        declared.members.len(),
        declared.catalogs.default.0.len(),
        declared.catalogs.named.len(),
        origins(&declared),
    ))
}
/// Where each entry of the default catalog says its package comes from, once a `catalog:` requirement takes its version.
fn origins(declared: &Declared) -> &'static str {
    let origins = declared
        .catalogs
        .default
        .0
        .iter()
        .map(|(name, version)| {
            format!(
                "{:?}",
                crate::domain::requirements::factory::new(
                    QuietKit,
                    crate::fixtures::contracts::packages()
                )
                .requirement(
                    Directory(""),
                    Binding(&name.0),
                    Spec(&version.0),
                    DependencyKind::Normal,
                    Optionality::Required,
                )
                .origin
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    Box::leak(origins.into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
