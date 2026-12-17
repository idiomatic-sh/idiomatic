//! Check the ordering operation with the production service.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::PieceOrderingServicePort;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading as found;
type Input = &'static [(Node, u32, u32)];
type Value = Option<Node>;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("outer_node_precedes_inner"),
    word: Word::Succeeds,
    input: || &[(Node::Ident, 2, 3), (Node::Field, 2, 5)],
    expect: Expect::Value(Some(Node::Field)),
}];

#[test]
fn succeeds() {
    check(&super::super::super::factory::new(
        QuietKit,
        crate::domain::grammar::factory::new(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn subject(input: Input) -> Value {
    let service =
        super::super::super::factory::new(QuietKit, crate::domain::grammar::factory::new(QuietKit));
    let mut pieces = found::placed(input);
    service.arrange(&mut pieces);
    pieces.nodes.first().map(|node| node.kind)
}

fn check(service: &impl PieceOrderingServicePort) {
    let mut pieces = found::placed(&[(Node::Ident, 5, 6), (Node::Field, 1, 7)]);
    let mut expected = found::placed(&[(Node::Ident, 5, 6), (Node::Field, 1, 7)]);
    expected.nodes.reverse();
    assert_ne!(pieces, expected);
    service.arrange(&mut pieces);
    assert_eq!(pieces, expected);
}
