//! The `manifest_reading` port's fake runs the port's contract.
use super::ManifestReadingFake;

#[test]
fn succeeds() {
    crate::outbound::manifest_reading::fixtures::contract::check(&ManifestReadingFake::default());
}
