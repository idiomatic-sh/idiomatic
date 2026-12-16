//! Verify that declining a prefix differs from returning an absent relation.
use super::types::PrefixResolution;
use crate::run::types::NodeTable;

#[test]
fn direct_resolution_preserves_zero_and_distinguishes_fallback() {
    assert_eq!(Option::from(PrefixResolution::Ready(0_u32)), Some(0));
    assert_eq!(Option::<u32>::from(PrefixResolution::Fallback), None);
}

#[test]
fn a_resolved_absent_table_does_not_delegate_to_the_kernel() {
    let absent = PrefixResolution::Ready(NodeTable::<u32>::Absent);
    assert!(matches!(Option::from(absent), Some(NodeTable::Absent)));
    assert!(matches!(
        Option::<NodeTable<u32>>::from(PrefixResolution::Fallback),
        None
    ));
}
