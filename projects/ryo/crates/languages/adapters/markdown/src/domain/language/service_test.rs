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
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_readme_is_read"),
        word: Word::Succeeds,
        input: || "crates/core/README.md",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("the_long_ending_is_read"),
        word: Word::Succeeds,
        input: || "docs/guide.markdown",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_text_file_is_declined"),
        word: Word::Succeeds,
        input: || "README.txt",
        expect: Expect::Value(false),
    },
    Case {
        name: CaseName("mdx_is_another_language"),
        word: Word::Succeeds,
        input: || "docs/page.mdx",
        expect: Expect::Value(false),
    },
];

/// Evaluates whether `path` is recognized as Markdown.
fn subject(path: Input) -> Value {
    super::factory::new(QuietKit).recognizes(SourcePath::from(path)) == Recognition::Reads
}

/// A native suffix followed by another extension no longer matches.
fn check(service: &impl LanguageServicePort) {
    assert_eq!(
        service.recognizes(SourcePath::from("guide.md")),
        Recognition::Reads
    );
    assert_eq!(
        service.recognizes(SourcePath::from("guide.md.txt")),
        Recognition::Declines
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
