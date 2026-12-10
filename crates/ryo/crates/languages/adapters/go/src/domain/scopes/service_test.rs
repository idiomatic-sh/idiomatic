//! Tests for `ScopesService`.

use super::interface::Scopes as _;
use super::service::ScopesService;
use super::types::Scopeness;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

type Input = Kind;
type Value = Scopeness;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("func_decl_opens_a_scope"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::FuncDecl),
        expect: Expect::Value(Scopeness::Scope),
    },
    Case {
        name: CaseName("func_lit_opens_a_scope"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::FuncLit),
        expect: Expect::Value(Scopeness::Scope),
    },
    Case {
        name: CaseName("block_stmt_is_inner"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::BlockStmt),
        expect: Expect::Value(Scopeness::Inner),
    },
];

fn subject(kind: Input) -> Value {
    ScopesService.scopeness(kind)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
