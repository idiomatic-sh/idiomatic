//! Verify fields against parsed Go source.

use super::interface::FieldsServicePort;
use super::types::FieldType;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
type Input = &'static [u8];
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("fields_populated"),
        word: Word::Succeeds,
        input: || b"package p\nfunc f(a, b int) {}\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("fields_boundary"),
        word: Word::Succeeds,
        input: || b"package p\nfunc f(int) {}\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn subject(source: Input) -> Value {
    let service = super::factory::new(QuietKit);
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);

    service
        .field_names(&tree, reading::position(&tree, Kind::Node(Node::Field), 0))
        .count()
}

fn check(service: &impl FieldsServicePort) {
    let source = b"package p\nfunc f(a, b int) {}\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let node = |kind, index| reading::position(&tree, Kind::Node(kind), index);

    let field = node(Node::Field, 0);
    assert_eq!(
        service.field_type(&tree, field),
        FieldType::Present(node(Node::Ident, 4))
    );
    assert_eq!(
        service.field_names(&tree, field).collect::<Vec<_>>(),
        [node(Node::Ident, 2), node(Node::Ident, 3)]
    );
}
