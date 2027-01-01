//! Unit tests verifying probe depth and stack budget schema conversions.

use super::schema::{
    DEEP_NESTING_DEPTH, ProbeNestingDepth, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
    StackByteBudget,
};

#[test]
fn probe_depth_and_stack_budget_round_trip() {
    let shallow = ProbeNestingDepth::from(SHALLOW_NESTING_DEPTH);
    assert_eq!(usize::from(shallow), 250_usize);

    let deep = ProbeNestingDepth::from(DEEP_NESTING_DEPTH);
    assert_eq!(usize::from(deep), 1_000_usize);

    let budget = StackByteBudget::from(STACK_PROBE_BYTES);
    assert_eq!(usize::from(budget), 128_usize * 1024_usize);
}
