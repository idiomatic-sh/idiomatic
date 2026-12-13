//! Unit tests for the `manifests` domain service.

use super::interface::Manifests as _;
use super::service::ManifestsService;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Scenarios exercising `ManifestsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Lists the manifest filenames owned by Rust.
    Names,
    /// Classify a repository path.
    Path(&'static str),
}

/// Case table for `manifests`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("declares_cargo_toml_as_rust_manifest"),
        word: Word::Succeeds,
        input: || Scenario::Names,
        expect: Expect::Value("Cargo.toml"),
    },
    Case {
        name: CaseName("cargo_manifest_in_package_is_configuration"),
        word: Word::Succeeds,
        input: || Scenario::Path("packages/app/Cargo.toml"),
        expect: Expect::Value("configuration"),
    },
    Case {
        name: CaseName("manifest_suffix_is_not_a_manifest"),
        word: Word::Succeeds,
        input: || Scenario::Path("src/NotCargo.toml"),
        expect: Expect::Value("source"),
    },
];

/// Runs one `manifests` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    let service = ManifestsService::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::FilesService::new(crate::fixtures::contract::QuietKit),
        crate::cargo_rows(crate::fixtures::contract::QuietKit),
    );
    match scenario {
        Scenario::Path(path) => match service.primary_role(ryo_language::SourcePath::from(path)) {
            ryo_language::PrimaryFileRole::Configuration => "configuration",
            ryo_language::PrimaryFileRole::Source => "source",
        },
        Scenario::Names => {
            let names: Vec<&str> = service
                .names()
                .iter()
                .map(|each| <&str>::from(*each))
                .collect();
            Box::leak(names.join(",").into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
