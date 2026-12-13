//! The `language` service's cases.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::{interface::LanguageServicePort as _, service::LanguageService};
use ryo_language::{Recognition, SourcePath};

/// A path.
type Input = &'static str;
/// Whether the language reads the file.
type Value = bool;
/// Infallible recognition test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_toml_file_is_read"),
        word: Word::Succeeds,
        input: || "crates/core/Cargo.toml",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_lock_file_written_in_toml_is_read"),
        word: Word::Succeeds,
        input: || "crates/core/Cargo.lock",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_file_of_another_language_is_declined"),
        word: Word::Succeeds,
        input: || "src/lib.rs",
        expect: Expect::Value(false),
    },
];

/// Runs recognition on `path`.
fn subject(path: Input) -> Value {
    LanguageService::new(crate::fixtures::contract::QuietKit).recognizes(SourcePath::from(path))
        == Recognition::Reads
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
