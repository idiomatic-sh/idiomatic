//! The `brace_format` port's fake runs the port's contract.
use super::BraceFormatFake;

#[test]
fn succeeds() {
    crate::outbound::brace_format::fixtures::contract::check(&BraceFormatFake);
}
