//! Contract, owner-thread, nested-spread, panic-abort, `WorkersAsked(0)`, and refusal tests for
//! [`SchedulerRayonOverAdapter`].

use super::adapter::SchedulerRayonOverAdapter;
use super::connection::OwnedPoolConnection;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::factory::{
    SharedPoolConnection, rayon as rayon_factory, rayon_over as rayon_over_factory,
};
use crate::outbound::scheduler::fixtures::contract::check;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::SchedulerPort as _;
use crate::outbound::scheduler::types::{SchedulerFailure, WorkersAsked};
use instrumentation::recording::Recorder;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Caller-owned wrapper implementing `AsRef<rayon::ThreadPool>` without `Arc` in public API.
struct OwnedPool(ThreadPool);

impl AsRef<ThreadPool> for OwnedPool {
    fn as_ref(&self) -> &ThreadPool {
        &self.0
    }
}

#[test]
fn passes_contract_across_owned_shared_and_default_worker_pools() {
    let pool = OwnedPool(
        ThreadPoolBuilder::new()
            .num_threads(2_usize)
            .build()
            .expect("build rayon pool"),
    );
    let adapter = SchedulerRayonOverAdapter::new(pool, NoopInstruments);
    check(&adapter);

    let via_owned = rayon_factory(WorkersAsked::from(2_u32), NoopInstruments);
    check(&via_owned);

    // WorkersAsked(0) must respect Rayon's default thread count (not clamp to 1 on multi-core).
    let shared_default = SharedPoolConnection::new(WorkersAsked::from(0_u32));
    let via_default = rayon_over_factory(shared_default, NoopInstruments);
    check(&via_default);

    let shared_two = SharedPoolConnection::new(WorkersAsked::from(2_u32));
    let via_shared = rayon_over_factory(shared_two, NoopInstruments);
    check(&via_shared);
}

#[test]
fn on_owner_lands_on_one_thread_and_nested_spread_finishes() {
    let recorder = Recorder::default();
    let adapter = SchedulerRayonOverAdapter::new(
        OwnedPoolConnection::new(WorkersAsked::from(2_u32)),
        recorder.clone(),
    );

    let first_owner = adapter
        .on_owner(|| thread::current().id())
        .expect("first owner");
    let second_owner = thread::scope(|scope| {
        scope
            .spawn(|| {
                adapter
                    .on_owner(|| thread::current().id())
                    .expect("second owner")
            })
            .join()
            .expect("join caller thread")
    });
    assert_eq!(
        first_owner, second_owner,
        "on_owner must always execute on worker zero"
    );

    let nested = adapter
        .spread(vec![1_u32, 2_u32], |outer, value| {
            let inner = adapter
                .spread(vec![10_u32, 20_u32], |inner_idx, item| {
                    item + u32::from(inner_idx)
                })
                .expect("nested spread inside spread succeeds");
            (u32::from(outer), value, inner.values)
        })
        .expect("outer spread succeeds");
    assert_eq!(
        nested.values,
        vec![
            (0_u32, 1_u32, vec![10_u32, 21_u32]),
            (1_u32, 2_u32, vec![10_u32, 21_u32]),
        ]
    );

    let snapshot = recorder.snapshot().expect("balanced spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("scheduler.spread")),
        "recorder must observe scheduler.spread"
    );
}

#[test]
fn refused_pool_and_panicking_job_abort_remaining_work_and_keep_spans_balanced() {
    let refused = SchedulerRayonOverAdapter::new(
        OwnedPoolConnection::refused(SchedulerError::Unavailable {
            reason: SchedulerFailure::from(String::from("pool refused")),
        }),
        NoopInstruments,
    );
    assert!(matches!(
        refused.spread(vec![1_u32], |_idx, val| val),
        Err(SchedulerError::Unavailable { .. })
    ));
    assert!(matches!(
        refused.on_owner(|| 1_u32),
        Err(SchedulerError::Unavailable { .. })
    ));

    let recorder = Recorder::default();
    let adapter = SchedulerRayonOverAdapter::new(
        OwnedPoolConnection::new(WorkersAsked::from(2_u32)),
        recorder.clone(),
    );
    let executed = AtomicUsize::new(0_usize);
    let jobs: Vec<u32> = (0_u32..200_u32).collect();
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        drop(adapter.spread(jobs, |idx, _val| {
            let _prev = executed.fetch_add(1_usize, Ordering::Relaxed);
            assert_ne!(u32::from(idx), 0_u32, "intentional job panic");
            thread::yield_now();
        }));
    }));
    let panic_payload = panicked.expect_err("job panic must reach caller");
    assert!(
        panic_payload.downcast_ref::<&str>().is_some()
            || panic_payload.downcast_ref::<String>().is_some(),
        "propagated job panic must carry a message"
    );
    assert!(
        executed.load(Ordering::Relaxed) < 200_usize,
        "abort flag should stop sibling workers from draining all 200 queued jobs after panic"
    );
    let snapshot = recorder
        .snapshot()
        .expect("spans must remain balanced even after job panic");
    assert!(
        !snapshot.threads.is_empty(),
        "scheduler must record instrumentation points"
    );
}
