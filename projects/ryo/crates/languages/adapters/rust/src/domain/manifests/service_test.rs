//! Unit tests for the `manifests` domain service.

use super::interface::Manifests as _;
use super::service::ManifestsService;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Scenarios exercising `ManifestsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Lists the manifest filenames owned by Rust.
    Names,
}

/// Case table for `manifests`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("declares_cargo_toml_as_rust_manifest"),
    word: Word::Succeeds,
    input: || Scenario::Names,
    expect: Expect::Value("Cargo.toml"),
}];

/// Runs one `manifests` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Names => {
            let names: Vec<&str> = ManifestsService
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
