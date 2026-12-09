//! Unit tests for `rule_dispatch::schema` (`inc_rule`).

use super::schema::inc_rule;
use crate::scan::concepts::outcomes::types::RuleCount;

#[test]
fn inc_rule_increments_monotonically() {
    let mut count = RuleCount::from(0_u64);
    inc_rule(&mut count);
    inc_rule(&mut count);
    assert_eq!(count, RuleCount::from(2_u64));
}
