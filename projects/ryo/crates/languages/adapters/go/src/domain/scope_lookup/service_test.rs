//! Tests for `ScopeLookupService`.

use super::interface::ScopeLookupServicePort;
use super::types::Scopeness;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::CellsServicePort as _;
use ryo_language::Position;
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
    let service = super::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit));
    service.scopeness(kind)
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::cells(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl ScopeLookupServicePort) {
    let source = b"package p\nfunc f(a, b int) {}\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, i| reading::position(&tree, Kind::Node(kind), i);
    let function = node(Node::FuncDecl, 0);
    let body = node(Node::BlockStmt, 0);
    assert_eq!(
        service.scopeness(Kind::Node(Node::FuncDecl)),
        Scopeness::Scope
    );
    assert_eq!(service.enclosing(&tree, body), function);
    assert_eq!(
        service.owner(&tree, body),
        ryo_provider_fixtures::cells(QuietKit).node_id(tree.file, function)
    );
    assert_eq!(
        service.scope_owner(&tree, function),
        ryo_provider_fixtures::cells(QuietKit).node_id(tree.file, Position::from(0_u32))
    );
}
