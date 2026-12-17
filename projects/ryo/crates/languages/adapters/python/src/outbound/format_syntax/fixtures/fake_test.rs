//! The `format_syntax` port's fake runs the port's contract.
use super::FormatSyntaxFake;

#[test]
fn succeeds() {
    crate::outbound::format_syntax::fixtures::contract::check(&FormatSyntaxFake);
}
