//! Shared behavioral contract that every `SchedulerOutboundPort` adapter and fake must pass.

use super::super::interface::SchedulerOutboundPort;
use super::super::types::{JobCount, Spread};

/// Runs the shared `SchedulerOutboundPort` contract against any healthy implementation.
pub(crate) fn check(adapter: &impl SchedulerOutboundPort) {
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

    let empty_workers: Spread<u32> = adapter
        .spread_workers(JobCount::from(0_u32), |number, _count| u32::from(number))
        .expect("zero-limit spread_workers succeeds");
    assert!(
        empty_workers.values.is_empty(),
        "zero-limit spread_workers must return empty Spread"
    );

    let worker_results = adapter
        .spread_workers(JobCount::from(4_u32), |number, active| {
            assert!(
                u32::from(active) >= 1_u32 && u32::from(active) <= 4_u32,
                "active worker share must lie in 1..=limit"
            );
            assert!(
                u32::from(number) < u32::from(active),
                "worker ordinal must be strictly less than active worker share"
            );
            (u32::from(number), u32::from(active))
        })
        .expect("non-zero spread_workers succeeds");
    assert!(
        !worker_results.values.is_empty() && worker_results.values.len() <= 4_usize,
        "spread_workers must return between 1 and limit worker answers"
    );
    let expected_active = u32::try_from(worker_results.values.len()).unwrap_or(u32::MAX);
    for (idx, &(ord, active)) in worker_results.values.iter().enumerate() {
        assert_eq!(usize::try_from(ord).unwrap_or(usize::MAX), idx);
        assert_eq!(active, expected_active);
    }
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
