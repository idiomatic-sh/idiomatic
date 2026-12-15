//! The `nodes` vocabulary cases.
use super::constants::STANDARD;
use super::types::Node;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use strum::EnumCount as _;

/// What a row asks: a node's name, how many nodes there are, or the standard.
type Input = Question;
/// The answer, as text or count.
type Value = Answer;
/// Unused failure type for infallible cases.
type Failure = ();

/// What a row asks of the vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The name of a node, as the standard names it.
    Name(Node),
    /// How many nodes there are.
    Count,
    /// The standard the names come from.
    Standard,
}

/// Answer produced by one `nodes` question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// Static vocabulary name or standard identifier.
    Text(&'static str),
    /// Node count.
    Count(usize),
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("node_is_named_as_the_standard_names_it"),
        word: Word::Succeeds,
        input: || Question::Name(Node::SourceFile),
        expect: Expect::Value(Answer::Text("source-file")),
    },
    Case {
        name: CaseName("the_names_come_from_the_standard"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Answer::Text("WHATWG HTML; parse5 8.0.0; SWC HTML 26.1.0")),
    },
    Case {
        name: CaseName("the_language_has_fifteen_nodes"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Answer::Count(15)),
    },
];

/// Evaluates one `nodes` vocabulary question.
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
