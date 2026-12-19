//! Tests for witness family pricing types.

use super::types::FamilyMask;
use super::types::{TestPrice, WitnessFamily};
use ryo_table::table::types::Count;

#[test]
fn default_prices_order_logic_and_shape_before_facts_and_schedule() {
    assert!(
        usize::from(Count::from(WitnessFamily::Logic))
            < usize::from(Count::from(WitnessFamily::Shape)),
        "logic checks must be cheaper than shape checks"
    );
    assert!(
        usize::from(Count::from(WitnessFamily::Shape))
            < usize::from(Count::from(WitnessFamily::Text)),
        "shape checks must be cheaper than text checks"
    );
    assert!(
        usize::from(Count::from(WitnessFamily::Text))
            < usize::from(Count::from(WitnessFamily::Fact)),
        "text checks must be cheaper than filled-fact checks"
    );
    assert!(
        usize::from(Count::from(WitnessFamily::Fact))
            < usize::from(Count::from(WitnessFamily::Schedule)),
        "fact checks must be cheaper than scheduled checks"
    );
}

#[test]
fn combined_price_unions_masks_and_takes_max_cost() {
    let shape = TestPrice {
        mask: FamilyMask::from(WitnessFamily::Shape),
        cost: Count::from(WitnessFamily::Shape),
    };
    let fact = TestPrice {
        mask: FamilyMask::from(WitnessFamily::Fact),
        cost: Count::from(WitnessFamily::Fact),
    };
    let both = shape | fact;
    assert_eq!(
        both.cost,
        Count::from(WitnessFamily::Fact),
        "combined cost must equal the maximum operand cost"
    );
    assert_eq!(
        both.mask.0,
        FamilyMask::from(WitnessFamily::Shape).0 | FamilyMask::from(WitnessFamily::Fact).0,
        "combined mask must union both family bits"
    );
}
