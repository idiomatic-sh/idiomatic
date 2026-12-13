//! Lexical scopes exclude ordinary value expressions.

use super::interface::Scopes as _;
use super::service::ScopesService;
use super::types::LexicalScope;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

type Input = Kind;
type Value = LexicalScope;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_file_is_a_scope"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::Program),
        expect: Expect::Value(LexicalScope::Opens),
    },
    Case {
        name: CaseName("a_block_owns_lexical_bindings"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::BlockStatement),
        expect: Expect::Value(LexicalScope::Opens),
    },
    Case {
        name: CaseName("a_call_is_not_a_scope"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::CallExpression),
        expect: Expect::Value(LexicalScope::Continues),
    },
];

/// Whether the row's kind opens a scope.
fn subject(input: Input) -> Value {
    ScopesService::new(
        &crate::fixtures::contract::QuietKit,
        &crate::name_facts(crate::fixtures::contract::QuietKit),
    )
    .opens(input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
