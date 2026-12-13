//! The `language` service's cases.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::interface::LanguageServicePort as _;

/// A path.
type Input = &'static str;
/// Whether the language reads the file.
type Value = bool;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_module_is_read"),
        word: Word::Succeeds,
        input: || "ci/gates.py",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_stub_is_read"),
        word: Word::Succeeds,
        input: || "typings/app.pyi",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_module_run_without_a_console_is_read"),
        word: Word::Succeeds,
        input: || "tools/app.pyw",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_file_of_another_language_is_declined"),
        word: Word::Succeeds,
        input: || "pyproject.toml",
        expect: Expect::Value(false),
    },
];

fn subject(path: Input) -> Value {
    crate::language(crate::fixtures::contract::QuietKit)
        .recognizes(ryo_language::SourcePath::from(path))
        == ryo_language::Recognition::Reads
}

#[test]
fn succeeds() {
    check_selected_files();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    run(CHECKS, Word::Succeeds, |check| {
        check();
        Ok(())
    });
}

fn explicit_primary_roles_distinguish_configuration_from_language_source() {
    let language = crate::language(crate::fixtures::contract::QuietKit);
    for path in ["pyproject.toml", "pkg/pyproject.toml", "Pipfile"] {
        assert_eq!(
            language.primary_role(
                ryo_language::SourcePath::from(path),
                &[
                    ryo_language::ManifestName::literal(b"Pipfile"),
                    ryo_language::ManifestName::literal(b"pyproject.toml")
                ]
            ),
            ryo_language::PrimaryFileRole::Configuration
        );
    }
    for path in [
        "invalid.py",
        "input.txt",
        "module.pyi",
        "pyproject.toml.py",
        "other.toml",
        "poetry.lock",
    ] {
        assert_eq!(
            language.primary_role(
                ryo_language::SourcePath::from(path),
                &[ryo_language::ManifestName::literal(b"pyproject.toml")]
            ),
            ryo_language::PrimaryFileRole::Source
        );
    }
}

/// Each check below states its own source and asserts its own outcome.
const CHECKS: &[Case<fn(), (), ()>] = &[Case {
    name: CaseName("explicit_primary_roles_distinguish_configuration_from_language_source"),
    word: Word::Succeeds,
    input: || explicit_primary_roles_distinguish_configuration_from_language_source,
    expect: Expect::Value(()),
}];

/// Select a source-shaped manifest under a test-only classification policy.
struct ProjectFiles;

impl ryo_language::Files for ProjectFiles {
    fn primary_role_from_manifests(
        &self,
        path: ryo_language::SourcePath<'_>,
        names: impl Iterator<Item = ryo_language::ManifestName>,
    ) -> ryo_language::PrimaryFileRole {
        assert_eq!(<&str>::from(path), "project.py");
        assert!(names.eq([ryo_language::ManifestName::literal(b"Pipfile")]));
        ryo_language::PrimaryFileRole::Configuration
    }
}

fn check_selected_files() {
    let language =
        super::service::LanguageService::new(ProjectFiles, crate::fixtures::contract::QuietKit);
    assert_eq!(
        language.primary_role(
            ryo_language::SourcePath::from("project.py"),
            &[ryo_language::ManifestName::literal(b"Pipfile")]
        ),
        ryo_language::PrimaryFileRole::Configuration
    );
}
