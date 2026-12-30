//! Contract test for `SyntaxTreeFake`.

use super::SyntaxTreeFake;

#[test]
fn fake_satisfies_syntax_tree_contract() {
    crate::outbound::syntax_tree::fixtures::contract::check(&SyntaxTreeFake);
}
