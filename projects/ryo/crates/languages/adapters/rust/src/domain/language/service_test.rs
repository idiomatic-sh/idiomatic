//! Unit tests for the `language` concept: file recognition and supported relation lookup.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::{interface::LanguageServicePort as _, service::LanguageService};
use ryo_language::{Recognition, SourcePath};

/// Scenarios exercising `LanguageService::recognizes`.
#[derive(Clone, Copy)]
enum Scenario {
    /// A `.rs` source path is recognized.
    RustSource(&'static str),
}

/// Case table for `language::service`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Recognition;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("rust_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Scenario::RustSource("src/lib.rs"),
        expect: Expect::Value(Recognition::Reads),
    },
    Case {
        name: CaseName("other_extension_is_not_recognized"),
        word: Word::Succeeds,
        input: || Scenario::RustSource("src/lib.py"),
        expect: Expect::Value(Recognition::Declines),
    },
    Case {
        name: CaseName("cargo_manifest_is_not_a_rust_source_file"),
        word: Word::Succeeds,
        input: || Scenario::RustSource("Cargo.toml"),
        expect: Expect::Value(Recognition::Declines),
    },
];

/// Runs `reads` for one scenario.
fn subject(scenario: Scenario) -> Recognition {
    match scenario {
        Scenario::RustSource(path) => LanguageService::new(crate::fixtures::contract::QuietKit)
            .recognizes(SourcePath::from(path)),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
