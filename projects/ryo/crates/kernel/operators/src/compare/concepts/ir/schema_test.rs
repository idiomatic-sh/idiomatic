//! Unit tests verifying Stage-2 IR identifier ordering and transparent wrapper invariants.

use super::schema::{BindingIndex, CompareBindingCount, RelationId, ScalarInt};

#[test]
fn ir_identifiers_preserve_ordering_and_equality() {
    assert!(RelationId(0_usize) < RelationId(1_usize));
    assert!(BindingIndex(1_usize) < BindingIndex(2_usize));
    assert_eq!(CompareBindingCount(3_usize).0, 3_usize);
    assert!(ScalarInt(-1_i64) < ScalarInt(1_i64));
}
