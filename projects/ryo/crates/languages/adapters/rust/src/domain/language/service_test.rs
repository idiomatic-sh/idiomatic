//! Unit tests for the `language` concept: file recognition and supported relation lookup.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

/// Scenarios exercising `LanguageServicePort::recognizes`.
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
        Scenario::RustSource(path) => {
            super::factory::new(QuietKit).recognizes(SourcePath::from(path))
        }
    }
}

/// A native suffix followed by another extension no longer matches.
fn check(service: &impl LanguageServicePort) {
    assert_eq!(
        service.recognizes(SourcePath::from("lib.rs")),
        Recognition::Reads
    );
    assert_eq!(
        service.recognizes(SourcePath::from("lib.rs.bak")),
        Recognition::Declines
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
