//! Shared behavioral contract that every `SchedulerOutboundPort` adapter and fake must pass.

use super::super::interface::{
    OwnerRunServicePort as _, SchedulerOutboundPort, SpreadRunServicePort as _,
    WorkersRunServicePort as _,
};
use super::super::types::{JobCount, ScheduledJobs, Spread};

/// Runs the shared `SchedulerOutboundPort` contract against any healthy implementation.
pub(crate) fn check<S>(adapter: &S)
where
    S: SchedulerOutboundPort,
{
    assert!(
        u32::from(adapter.slots()) >= 1_u32,
        "healthy scheduler must report at least one job slot"
    );

    let empty: Spread<u32> = S::SpreadSession::from((adapter, |_number, value| value))
        .spread(ScheduledJobs(Vec::<u32>::new()))
        .expect("empty job batch succeeds");
    assert!(
        empty.values.is_empty(),
        "empty job batch must produce empty Spread"
    );

    let inputs: Vec<u32> = (0_u32..32_u32).collect();
    let ordered = S::SpreadSession::from((adapter, |number, value: u32| {
        assert_eq!(
            u32::from(number),
            value,
            "job number must match original input index"
        );
        value.wrapping_mul(3_u32).wrapping_add(1_u32)
    }))
    .spread(ScheduledJobs(inputs))
    .expect("non-empty batch succeeds");
    let expected: Vec<u32> = (0_u32..32_u32)
        .map(|value| value.wrapping_mul(3_u32).wrapping_add(1_u32))
        .collect();
    assert_eq!(
        ordered.values, expected,
        "spread must return values in deterministic job-index order"
    );

    let owner_answer = S::OwnerSession::from((adapter, || 42_u32))
        .on_owner()
        .expect("on_owner executes callback cleanly");
    assert_eq!(owner_answer, 42_u32);

    let nested = S::OwnerSession::from((adapter, || {
        S::SpreadSession::from((adapter, |number, value| value + u32::from(number)))
            .spread(ScheduledJobs(vec![10_u32, 20_u32, 30_u32]))
            .expect("nested spread inside on_owner succeeds")
    }))
    .on_owner()
    .expect("outer on_owner succeeds");
    assert_eq!(nested.values, vec![10_u32, 21_u32, 32_u32]);

    let empty_workers: Spread<u32> =
        S::WorkersSession::from((adapter, |number, _count| u32::from(number)))
            .spread_workers(JobCount::from(0_u32))
            .expect("zero-limit spread_workers succeeds");
    assert!(
        empty_workers.values.is_empty(),
        "zero-limit spread_workers must return empty Spread"
    );

    let worker_results = S::WorkersSession::from((adapter, |number, active| {
        assert!(
            u32::from(active) >= 1_u32 && u32::from(active) <= 4_u32,
            "active worker share must lie in 1..=limit"
        );
        assert!(
            u32::from(number) < u32::from(active),
            "worker ordinal must be strictly less than active worker share"
        );
        (u32::from(number), u32::from(active))
    }))
    .spread_workers(JobCount::from(4_u32))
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
