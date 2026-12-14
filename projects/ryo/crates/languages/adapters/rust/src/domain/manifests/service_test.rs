//! Unit tests for the `manifests` domain service.

use super::interface::ManifestsServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use ryo_language::{Files, ManifestName, PrimaryFileRole, SourcePath};

/// Treat even Cargo manifests as source to prove the caller chooses classification.
struct SourceOnly;

impl Files for SourceOnly {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        assert_eq!(<&str>::from(path), "packages/app/Cargo.toml");
        assert!(names.map(<&str>::from).eq(["Cargo.toml"]));
        PrimaryFileRole::Source
    }
}

/// Scenarios exercising `ManifestsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Lists the manifest filenames owned by Rust.
    Names,
    /// Use the caller's classifier instead of native Cargo recognition.
    Override,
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
        name: CaseName("caller_can_override_cargo_classification"),
        word: Word::Succeeds,
        input: || Scenario::Override,
        expect: Expect::Value("source"),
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
    let native = || {
        super::factory::new(
            QuietKit,
            ryo_language::author::concepts::files::factory::new(QuietKit),
        )
    };
    let role = |answer| match answer {
        PrimaryFileRole::Configuration => "configuration",
        PrimaryFileRole::Source => "source",
    };
    match scenario {
        Scenario::Path(path) => role(native().primary_role(SourcePath::from(path))),
        Scenario::Override => role(
            super::factory::new(QuietKit, SourceOnly)
                .primary_role(SourcePath::from("packages/app/Cargo.toml")),
        ),
        Scenario::Names => {
            let names: Vec<&str> = native()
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
