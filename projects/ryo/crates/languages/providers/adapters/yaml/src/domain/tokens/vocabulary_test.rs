//! Verify YAML `Token` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Token;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the YAML token vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Standard spelling of one token kind.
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
        name: CaseName("doc_start_token_matches_standard_name"),
        word: Word::Succeeds,
        input: || Question::Name(Token::DocStart),
        expect: Expect::Value("doc-start"),
    },
    Case {
        name: CaseName("colon_token_matches_standard_name"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Colon),
        expect: Expect::Value("colon"),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("YAML 1.2.2 (Lexical Tokens)"),
    },
    Case {
        name: CaseName("token_count_matches_standard"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("19"),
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
