//! Verify Haskell `Node` vocabulary names, count, and pinned standard.

use super::constants::STANDARD;
use super::types::Node;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::EnumCount as _;

/// Question asked against the Haskell node vocabulary.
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
        name: CaseName("haskell_root_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::Haskell),
        expect: Expect::Value("haskell"),
    },
    Case {
        name: CaseName("header_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::Header),
        expect: Expect::Value("header"),
    },
    Case {
        name: CaseName("standard_matches_pinned_grammar"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("Haskell 2010 / GHC2024 Report (Syntax Productions)"),
    },
    Case {
        name: CaseName("node_count_matches_concrete_grammar"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("170"),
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
