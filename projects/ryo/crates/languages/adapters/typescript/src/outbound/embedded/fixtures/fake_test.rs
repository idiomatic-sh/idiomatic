//! Exercise the same host-reader contract as the real adapters.

#[test]
fn succeeds() {
    super::super::contract::check(&super::EmbeddedFake, ".component");
}
