//! The `nodes` vocabulary cases: every ASDL node kind is named uniquely in kebab case.

use super::constants::STANDARD;
use super::types::Node;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::{EnumCount as _, IntoEnumIterator as _};

/// What a row asks of the node vocabulary.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The kebab-case name of a node.
    Name(Node),
    /// The standard the names come from.
    Standard,
    /// Total node count with unique kebab-case names.
    Count,
}

type Input = Question;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_definition_is_named_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Name(Node::FunctionDef),
        expect: Expect::Value("function-def"),
    },
    Case {
        name: CaseName("a_product_type_is_named_as_the_standard_writes_it"),
        word: Word::Succeeds,
        input: || Question::Name(Node::MatchCase),
        expect: Expect::Value("match-case"),
    },
    Case {
        name: CaseName("standard_identifies_cpython_ast"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("CPython 3.15.0rc2 ast"),
    },
    Case {
        name: CaseName("all_node_names_are_unique"),
        word: Word::Succeeds,
        input: || Question::Count,
        expect: Expect::Value("113"),
    },
];

fn subject(given: Input) -> Result<Value, Failure> {
    match given {
        Question::Name(node) => Ok(<&str>::from(syntax_types::kind_name(Kind::Node(node)))),
        Question::Standard => Ok(STANDARD),
        Question::Count => {
            let mut names: Vec<&str> = Node::iter()
                .map(|node| <&str>::from(syntax_types::kind_name(Kind::Node(node))))
                .collect();
            names.sort_unstable();
            names.dedup();
            if names.len() != Node::COUNT {
                return Err(());
            }
            Ok(Box::leak(Node::COUNT.to_string().into_boxed_str()))
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
