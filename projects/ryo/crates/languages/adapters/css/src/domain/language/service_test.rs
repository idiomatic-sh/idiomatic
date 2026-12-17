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
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_css_file_is_read"),
        word: Word::Succeeds,
        input: || "styles/theme.css",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("the_ending_is_read_in_any_case"),
        word: Word::Succeeds,
        input: || "Site.CSS",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_preprocessor_file_is_declined"),
        word: Word::Succeeds,
        input: || "site.scss",
        expect: Expect::Value(false),
    },
    Case {
        name: CaseName("a_file_of_another_language_is_declined"),
        word: Word::Succeeds,
        input: || "index.html",
        expect: Expect::Value(false),
    },
];

/// Checks whether `reads` recognizes `path` as CSS.
fn subject(path: Input) -> Value {
    super::factory::new(QuietKit).recognizes(SourcePath::from(path)) == Recognition::Reads
}

/// A native suffix followed by another extension no longer matches.
fn check(service: &impl LanguageServicePort) {
    assert_eq!(
        service.recognizes(SourcePath::from("site.css")),
        Recognition::Reads
    );
    assert_eq!(
        service.recognizes(SourcePath::from("site.css.map")),
        Recognition::Declines
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
