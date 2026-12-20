//! Exercise literal token lookup on string and numeric declarations.

use super::interface::StringTokenServicePort;
use super::types::FoundStringToken;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading;
type Input = &'static [u8];
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("quoted_literal"),
        word: Word::Succeeds,
        input: || b"package p\nconst s = \"x\"\n",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("integer_literal"),
        word: Word::Succeeds,
        input: || b"package p\nconst n = 2\n",
        expect: Expect::Value(false),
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
    let literal = reading::position(&tree, Kind::Node(Node::BasicLit), 0);
    matches!(
        service.string_token(&tree, literal),
        FoundStringToken::Present(_)
    )
}

fn check(service: &impl StringTokenServicePort) {
    let source = b"package p\nvar s, n = `raw`, 2\n";
    let table = reading::tree_of(source);
    let tree = reading::walked(table.as_ref(), source);
    let literal = reading::position(&tree, Kind::Node(Node::BasicLit), 0);
    let number = reading::position(&tree, Kind::Node(Node::BasicLit), 1);
    let token = reading::position(&tree, Kind::Token(Token::String), 0);
    assert_eq!(
        service.string_token(&tree, literal),
        FoundStringToken::Present(token)
    );
    assert_eq!(
        service.string_token(&tree, number),
        FoundStringToken::Absent
    );
}
