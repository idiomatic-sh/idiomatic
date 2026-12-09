//! Unit tests for `WorkEntry` and `GroupKey` ordering.

use super::types::{ProgramsAddress, WorkGroupKey};
use crate::scan::concepts::outcomes::types::BindingPlace;
use ryo_operators::RuleOrdinal;
use ryo_table::Count;

#[test]
fn group_key_orders_by_program_rule_and_binding() {
    let first = WorkGroupKey {
        programs_ptr: ProgramsAddress(1_usize),
        rule: RuleOrdinal::from(0_u32),
        binding: BindingPlace(Count::from(0_usize)),
    };
    let second = WorkGroupKey {
        programs_ptr: ProgramsAddress(1_usize),
        rule: RuleOrdinal::from(1_u32),
        binding: BindingPlace(Count::from(0_usize)),
    };
    assert!(first < second);
}
