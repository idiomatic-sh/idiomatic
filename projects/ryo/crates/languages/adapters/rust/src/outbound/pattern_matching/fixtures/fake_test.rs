//! Run the same observable contract as the production adapter.
use super::PatternMatchingFake;

#[test]
fn passes_contract() {
    super::super::contract::check(&PatternMatchingFake);
}
