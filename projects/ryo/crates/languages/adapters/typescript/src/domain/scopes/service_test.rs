//! Lexical scopes exclude ordinary value expressions.

use super::interface::ScopesServicePort as _;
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
    reader().opens(input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::ScopesServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    let names = crate::domain::name_facts::factory::new(instruments, views.clone(), syntax.clone());
    super::factory::new(instruments, views, syntax, names)
}
