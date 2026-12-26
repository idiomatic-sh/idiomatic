//! Verify `SyntaxTreeFake` satisfies the shared `syntax_tree` port contract.

use super::SyntaxTreeFake;

#[test]
fn fake_satisfies_syntax_tree_contract() {
    crate::outbound::syntax_tree::fixtures::contract::check(&SyntaxTreeFake);
}
