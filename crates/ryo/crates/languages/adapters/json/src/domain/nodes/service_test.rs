//! The `nodes` service's cases.

use super::service::standard;
use super::types::Node;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::Kind;
use strum::EnumCount as _;

/// What a row asks: a node's name, how many nodes there are, or the standard.
type Input = Question;
/// The answer, as text.
type Value = &'static str;
/// Node vocabulary checks never fail.
type Failure = ();

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The name of a node, as the standard names it.
    Name(Node),
    /// How many nodes there are.
    Count,
    /// The standard the names come from.
    Standard,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("node_is_named_as_the_standard_names_it"),
        word: Word::Succeeds,
        input: || Question::Name(Node::JsonText),
        expect: Expect::Value("json-text"),
    },
    Case {
        name: CaseName("the_names_come_from_the_standard"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(
            "RFC 8259, the JSON Data Interchange Format (STD 90, December 2017), section 2 and its ABNF in the pinned `tests/fixtures/standard/json.abnf`",
        ),
    },
    Case {
        name: CaseName("the_language_has_four_nodes"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("4"),
    },
];

/// Answers one node vocabulary question.
fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Name(each) => <&str>::from(kind_name(Kind::Node(each))).to_owned(),
        Question::Count => Node::COUNT.to_string(),
        Question::Standard => <&str>::from(standard()).to_owned(),
    };
    match answer.as_str() {
        "json-text" => "json-text",
        "4" => "4",
        _ if answer == <&str>::from(standard()) => <&str>::from(standard()),
        _ => "unexpected",
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
