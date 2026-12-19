//! Run the same observable contract as the production adapter.
use super::ManifestFake;

#[test]
fn passes_contract() {
    super::super::contract::check(&ManifestFake);
}
