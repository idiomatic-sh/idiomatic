//! Verify scopes against parsed Go source.
use super::interface::ScopesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{node_cell, span_of};
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading::{position, tree_of, walked};
type Input = &'static [u8];
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scopes_populated"),
        word: Word::Succeeds,
        input: || b"package p\nfunc f(a int) {}\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("scopes_boundary"),
        word: Word::Succeeds,
        input: || b"package p\n",
        expect: Expect::Value(1),
    },
];

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::domain::scope_lookup::factory::new(QuietKit),
    ));
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn subject(source: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::scope_lookup::factory::new(QuietKit),
    );
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);

    service.scope_rows(&tree).count()
}

fn check(service: &impl ScopesServicePort) {
    let source = b"package p\nfunc f(a int) {}\n";
    let table = tree_of(source);
    let tree = walked(table.as_ref(), source);
    let node = |kind, index| position(&tree, Kind::Node(kind), index);

    let root = node(Node::File, 0);
    let function = node(Node::FuncDecl, 0);
    let file = ryo_language::ScopeRow {
        parent: node_cell(&tree, root),
        child: node_cell(&tree, root),
        file: tree.file,
        span: span_of(&tree, root),
    };
    let local = ryo_language::ScopeRow {
        parent: node_cell(&tree, root),
        child: node_cell(&tree, function),
        file: tree.file,
        span: span_of(&tree, function),
    };
    assert_eq!(service.scope_rows(&tree).collect::<Vec<_>>(), [file, local]);
}
