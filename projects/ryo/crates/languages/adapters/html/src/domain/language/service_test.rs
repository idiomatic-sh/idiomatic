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
/// Unused failure type for infallible cases.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_html_file_is_read"),
        word: Word::Succeeds,
        input: || "src/main.html",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_htm_file_is_read"),
        word: Word::Succeeds,
        input: || "site/index.htm",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_file_of_another_language_is_declined"),
        word: Word::Succeeds,
        input: || "README.md",
        expect: Expect::Value(false),
    },
];

/// Evaluates whether `path` is recognized as HTML.
fn subject(path: Input) -> Value {
    super::factory::new(QuietKit).recognizes(SourcePath::from(path)) == Recognition::Reads
}

/// A native suffix followed by another extension no longer matches.
fn check(service: &impl LanguageServicePort) {
    assert_eq!(
        service.recognizes(SourcePath::from("page.html")),
        Recognition::Reads
    );
    assert_eq!(
        service.recognizes(SourcePath::from("page.html.txt")),
        Recognition::Declines
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
