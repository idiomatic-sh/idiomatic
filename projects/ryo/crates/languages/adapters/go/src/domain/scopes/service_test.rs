//! Verify scopes against parsed Go source.

use super::interface::ScopesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
use ryo_language::Element;
use ryo_language::ScopeRow;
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
        crate::domain::scope_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
    ));
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn subject(source: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::scope_lookup::factory::new(QuietKit, ryo_provider_fixtures::cells(QuietKit)),
    );
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);

    service.scope_rows(&tree).count()
}

fn check(service: &impl ScopesServicePort) {
    let source = b"package p\nfunc f(a int) {}\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);

    let root = node(Node::File, 0);
    let function = node(Node::FuncDecl, 0);
    let file = ScopeRow {
        parent: reading::node_cell(&tree, root),
        child: reading::node_cell(&tree, root),
        file: tree.file,
        span: Element::from((tree.table, root)).span,
    };
    let local = ScopeRow {
        parent: reading::node_cell(&tree, root),
        child: reading::node_cell(&tree, function),
        file: tree.file,
        span: Element::from((tree.table, function)).span,
    };
    assert_eq!(service.scope_rows(&tree).collect::<Vec<_>>(), [file, local]);
}
