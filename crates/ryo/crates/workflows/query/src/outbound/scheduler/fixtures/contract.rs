//! Shared behavioral contract that every `SchedulerPort` adapter and fake must pass.

use super::super::interface::SchedulerPort;
use super::super::types::Spread;

/// Runs the shared `SchedulerPort` contract against any healthy implementation.
pub(crate) fn check(adapter: &impl SchedulerPort) {
    assert!(
        u32::from(adapter.workers()) >= 1_u32,
        "healthy scheduler must report at least one worker"
    );

    let empty: Spread<u32> = adapter
        .spread(Vec::<u32>::new(), |_number, value| value)
        .expect("empty job batch succeeds");
    assert!(
        empty.values.is_empty(),
        "empty job batch must produce empty Spread"
    );

    let inputs: Vec<u32> = (0_u32..32_u32).collect();
    let ordered = adapter
        .spread(inputs, |number, value| {
            assert_eq!(
                u32::from(number),
                value,
                "job number must match original input index"
            );
            value.wrapping_mul(3_u32).wrapping_add(1_u32)
        })
        .expect("non-empty batch succeeds");
    let expected: Vec<u32> = (0_u32..32_u32)
        .map(|value| value.wrapping_mul(3_u32).wrapping_add(1_u32))
        .collect();
    assert_eq!(
        ordered.values, expected,
        "spread must return values in deterministic job-index order"
    );

    let owner_answer = adapter
        .on_owner(|| 42_u32)
        .expect("on_owner executes callback cleanly");
    assert_eq!(owner_answer, 42_u32);

    let nested = adapter
        .on_owner(|| {
            adapter
                .spread(vec![10_u32, 20_u32, 30_u32], |number, value| {
                    value + u32::from(number)
                })
                .expect("nested spread inside on_owner succeeds")
        })
        .expect("outer on_owner succeeds");
    assert_eq!(nested.values, vec![10_u32, 21_u32, 32_u32]);
}
