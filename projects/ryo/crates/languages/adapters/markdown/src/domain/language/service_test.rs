//! The `language` service's cases.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::{interface::LanguageServicePort as _, service::LanguageService};
use ryo_language::{Recognition, SourcePath};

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
    LanguageService::new(crate::fixtures::contract::QuietKit).recognizes(SourcePath::from(path))
        == Recognition::Reads
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
