//! Verify Elixir `Token` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Token;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the Elixir token vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Kebab-case spelling of one token kind.
    Name(Token),
    /// Total token kind count.
    Count,
    /// Pinned grammar standard identifier.
    Standard,
}

/// Answer returned for a token vocabulary question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// Static text answer.
    Text(&'static str),
    /// Total enum variant count.
    Count(usize),
}

type Input = Question;
type Value = Answer;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("comment_token_matches_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Token::Comment),
        expect: Expect::Value(Answer::Text("comment")),
    },
    Case {
        name: CaseName("op_pipe_token_matches_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Token::OpPipe),
        expect: Expect::Value(Answer::Text("op-pipe")),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Answer::Text(STANDARD)),
    },
    Case {
        name: CaseName("token_count_matches_standard"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Answer::Count(Token::COUNT)),
    },
];

fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => {
            Answer::Text(<&str>::from(syntax_types::kind_name(Kind::Token(each))))
        }
        Question::Count => Answer::Count(Token::COUNT),
        Question::Standard => Answer::Text(STANDARD),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
