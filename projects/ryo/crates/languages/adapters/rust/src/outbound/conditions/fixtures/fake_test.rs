//! Run the same observable contract as the production adapter.
use super::ConditionsFake;

#[test]
fn passes_contract() {
    super::super::contract::check(&ConditionsFake);
}
