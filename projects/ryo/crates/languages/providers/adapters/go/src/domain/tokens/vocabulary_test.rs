//! Verify Go `Token` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Token;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the Go token vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Kebab-case spelling of one token kind.
    Name(Token),
    /// Total token kind count.
    Count,
    /// Pinned grammar standard identifier.
    Standard,
}

type Input = Question;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("comment_token_is_named_comment"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Comment),
        expect: Expect::Value("comment"),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("tree-sitter-go 0.25.0 tokens"),
    },
    Case {
        name: CaseName("token_count_matches_grammar"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("76"),
    },
];

fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => <&str>::from(syntax_types::kind_name(Kind::Token(each))),
        Question::Count => Box::leak(Token::COUNT.to_string().into_boxed_str()),
        Question::Standard => STANDARD,
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
