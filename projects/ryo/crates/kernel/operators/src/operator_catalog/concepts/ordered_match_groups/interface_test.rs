//! A borrowed matcher must select the original policy for every column loan.
use super::interface::OrderedMatchGroupsServicePort;
use instrumentation::Off;
use std::ptr;

#[test]
fn borrowing_the_policy_preserves_the_workers_selection() {
    let owner = super::factory::new(
        Off,
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
    );
    let policy = owner.group_policy();
    let borrowed = &owner;
    assert!(ptr::eq(
        policy,
        OrderedMatchGroupsServicePort::group_policy(&borrowed)
    ));
}
