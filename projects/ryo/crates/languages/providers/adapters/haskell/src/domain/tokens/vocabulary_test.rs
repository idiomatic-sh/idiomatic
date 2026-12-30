//! Verify Haskell `Token` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Token;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the Haskell token vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Kebab-case spelling of one token kind.
    Name(Token),
    /// Total concrete token kind count.
    Count,
    /// Pinned grammar standard identifier.
    Standard,
}

type Input = Question;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("comment_token_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Comment),
        expect: Expect::Value("comment"),
    },
    Case {
        name: CaseName("haddock_token_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Haddock),
        expect: Expect::Value("haddock"),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("Haskell 2010 / GHC2024 Report (§2 Lexical Structure)"),
    },
    Case {
        name: CaseName("token_count_matches_concrete_grammar"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("82"),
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
