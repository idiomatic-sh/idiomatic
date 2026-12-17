//! The `language` service's cases.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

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
    super::factory::new(QuietKit).recognizes(SourcePath::from(path)) == Recognition::Reads
}

/// A native suffix followed by another extension no longer matches.
fn check(service: &impl LanguageServicePort) {
    assert_eq!(
        service.recognizes(SourcePath::from("config.toml")),
        Recognition::Reads
    );
    assert_eq!(
        service.recognizes(SourcePath::from("config.toml.bak")),
        Recognition::Declines
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
