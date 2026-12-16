//! Verify that declining a prefix differs from returning an absent relation.
use super::types::PrefixResolution;
use crate::run::types::NodeTable;

#[test]
fn direct_resolution_preserves_zero_and_distinguishes_fallback() {
    assert_eq!(Option::from(PrefixResolution::Ready(0_u32)), Some(0));
    assert_eq!(Option::<u32>::from(PrefixResolution::Fallback), None);
}

#[test]
fn resolved_absence_converts_to_some_while_fallback_converts_to_none() {
    let absent = PrefixResolution::Ready(NodeTable::<u32>::Absent);
    assert!(matches!(Option::from(absent), Some(NodeTable::Absent)));
    assert!(Option::<NodeTable<u32>>::from(PrefixResolution::Fallback).is_none());
}
