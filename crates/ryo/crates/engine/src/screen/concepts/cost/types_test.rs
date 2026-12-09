//! Tests for witness family pricing types.

use super::service::{default_family_cost, family_bit};
use super::types::{TestPrice, WitnessFamily};

#[test]
fn default_prices_order_logic_and_shape_before_facts_and_schedule() {
    assert!(
        usize::from(default_family_cost(WitnessFamily::Logic))
            < usize::from(default_family_cost(WitnessFamily::Shape)),
        "logic checks must be cheaper than shape checks"
    );
    assert!(
        usize::from(default_family_cost(WitnessFamily::Shape))
            < usize::from(default_family_cost(WitnessFamily::Text)),
        "shape checks must be cheaper than text checks"
    );
    assert!(
        usize::from(default_family_cost(WitnessFamily::Text))
            < usize::from(default_family_cost(WitnessFamily::Fact)),
        "text checks must be cheaper than filled-fact checks"
    );
    assert!(
        usize::from(default_family_cost(WitnessFamily::Fact))
            < usize::from(default_family_cost(WitnessFamily::Schedule)),
        "fact checks must be cheaper than scheduled checks"
    );
}

#[test]
fn combined_price_unions_masks_and_takes_max_cost() {
    let shape = TestPrice::of_family(
        WitnessFamily::Shape,
        default_family_cost(WitnessFamily::Shape),
    );
    let fact = TestPrice::of_family(
        WitnessFamily::Fact,
        default_family_cost(WitnessFamily::Fact),
    );
    let both = shape.combined(fact);
    assert_eq!(
        both.cost,
        default_family_cost(WitnessFamily::Fact),
        "combined cost must equal the maximum operand cost"
    );
    assert_eq!(
        both.mask.0,
        family_bit(WitnessFamily::Shape).0 | family_bit(WitnessFamily::Fact).0,
        "combined mask must union both family bits"
    );
}
