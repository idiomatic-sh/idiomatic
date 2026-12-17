//! The `literal_expression` port's fake runs the port's contract.
use super::LiteralExpressionFake;

#[test]
fn succeeds() {
    crate::outbound::literal_expression::fixtures::contract::check(&LiteralExpressionFake);
}
