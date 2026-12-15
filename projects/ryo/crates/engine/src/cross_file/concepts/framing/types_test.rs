//! Unit tests for `WorkEntry` and `GroupKey` ordering.

use super::types::{LoadIndex, WorkGroupKey};
use crate::scan::concepts::outcomes::types::BindingPlace;
use ryo_operators::RuleOrdinal;
use ryo_table::table::types::Count;

#[test]
fn group_key_orders_by_load_index_rule_and_binding() {
    let first = WorkGroupKey {
        load: LoadIndex(0_usize),
        rule: RuleOrdinal::from(0_u32),
        binding: BindingPlace(Count::from(0_usize)),
    };
    let second = WorkGroupKey {
        load: LoadIndex(0_usize),
        rule: RuleOrdinal::from(1_u32),
        binding: BindingPlace(Count::from(0_usize)),
    };
    let third = WorkGroupKey {
        load: LoadIndex(1_usize),
        rule: RuleOrdinal::from(0_u32),
        binding: BindingPlace(Count::from(0_usize)),
    };
    assert!(first < second);
    assert!(second < third);
}
