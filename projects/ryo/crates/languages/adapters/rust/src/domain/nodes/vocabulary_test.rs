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
/// The answer, as text.
type Value = &'static str;
/// Case refusal type.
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
        name: CaseName("a_node_is_named_as_the_kind_of_the_parser"),
        word: Word::Succeeds,
        input: || Question::Name(Node::PathSegment),
        expect: Expect::Value("path-segment"),
    },
    Case {
        name: CaseName("the_node_of_a_file_is_source_file"),
        word: Word::Succeeds,
        input: || Question::Name(Node::SourceFile),
        expect: Expect::Value("source-file"),
    },
    Case {
        name: CaseName("the_names_come_from_the_pinned_parser"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("ra_ap_parser 0.0.347"),
    },
    Case {
        name: CaseName("there_are_169_nodes"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("169"),
    },
];

fn subject(question: Input) -> Value {
    match question {
        Question::Name(each) => <&str>::from(syntax_types::kind_name(Kind::Node(each))),
        Question::Count => Box::leak(Node::COUNT.to_string().into_boxed_str()),
        Question::Standard => STANDARD,
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
