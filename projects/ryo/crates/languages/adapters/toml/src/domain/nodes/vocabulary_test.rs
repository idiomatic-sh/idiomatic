//! The `nodes` vocabulary cases.
use super::constants::STANDARD;
use super::types::Node;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use std::borrow::Cow;
use strum::EnumCount as _;

/// What a row asks: a node's name, how many nodes there are, or the standard.
type Input = Question;
/// The answer, as text.
type Value = Cow<'static, str>;
/// Infallible unit test.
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

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_node_is_named_as_the_rule_of_the_abnf"),
        word: Word::Succeeds,
        input: || Question::Name(Node::StdTable),
        expect: Expect::Value(Cow::Borrowed("std-table")),
    },
    Case {
        name: CaseName("the_node_of_the_whole_file_is_toml"),
        word: Word::Succeeds,
        input: || Question::Name(Node::Toml),
        expect: Expect::Value(Cow::Borrowed("toml")),
    },
    Case {
        name: CaseName("the_names_come_from_the_abnf_of_toml_1_1"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value(Cow::Borrowed("toml.abnf 1.1.0")),
    },
    Case {
        name: CaseName("there_are_seven_nodes"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value(Cow::Borrowed("7")),
    },
];

/// Evaluates one `nodes` service question.
fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => {
            Cow::Borrowed(<&str>::from(syntax_types::kind_name(Kind::Node(each))))
        }
        Question::Count => Cow::Owned(Node::COUNT.to_string()),
        Question::Standard => Cow::Borrowed(STANDARD),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
