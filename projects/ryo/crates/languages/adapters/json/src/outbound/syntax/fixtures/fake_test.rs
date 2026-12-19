//! The `syntax` port's fake runs the port's contract.

use super::SyntaxFake;

#[test]
fn succeeds() {
    crate::outbound::syntax::fixtures::contract::check(&SyntaxFake::new());
}
