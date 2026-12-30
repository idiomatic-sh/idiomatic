//! Verify Markdown `Node` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Node;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the Markdown node vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Kebab-case spelling of one node kind.
    Name(Node),
    /// Total concrete node kind count.
    Count,
    /// Pinned grammar standard identifier.
    Standard,
}

type Input = Question;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("document_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::Document),
        expect: Expect::Value("document"),
    },
    Case {
        name: CaseName("fenced_code_block_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::FencedCodeBlock),
        expect: Expect::Value("fenced-code-block"),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("CommonMark 0.31.2 + GitHub Flavored Markdown 0.29"),
    },
    Case {
        name: CaseName("node_count_matches_concrete_grammar"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("29"),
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
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
