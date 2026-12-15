//! Exercise the same host-reader contract as the real adapters.
use super::EmbeddedFake;

#[test]
fn succeeds() {
    super::super::contract::check(&EmbeddedFake, ".component");
}
