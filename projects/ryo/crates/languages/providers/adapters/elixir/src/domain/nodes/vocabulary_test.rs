//! Verify Elixir `Node` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Node;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the Elixir node vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Kebab-case spelling of one node kind.
    Name(Node),
    /// Total concrete node kind count.
    Count,
    /// Pinned grammar standard identifier.
    Standard,
}

/// Answer returned for a vocabulary question.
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
        name: CaseName("source_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::Source),
        expect: Expect::Value(Answer::Text("source")),
    },
    Case {
        name: CaseName("binary_operator_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::BinaryOperator),
        expect: Expect::Value(Answer::Text("binary-operator")),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Answer::Text(STANDARD)),
    },
    Case {
        name: CaseName("node_count_matches_concrete_grammar"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Answer::Count(Node::COUNT)),
    },
];

fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => {
            Answer::Text(<&str>::from(syntax_types::kind_name(Kind::Node(each))))
        }
        Question::Count => Answer::Count(Node::COUNT),
        Question::Standard => Answer::Text(STANDARD),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
