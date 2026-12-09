//! Contract, owner-thread, nested-spread, unwind, and refusal tests for [`SchedulerRayonAdapter`].

use super::adapter::SchedulerRayonAdapter;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::factory::rayon as rayon_factory;
use crate::outbound::scheduler::fixtures::contract::check;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::SchedulerPort as _;
use crate::outbound::scheduler::types::{SchedulerFailure, WorkerCount, WorkersAsked};
use instrumentation::recording::Recorder;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread;

#[test]
fn passes_contract() {
    let adapter = SchedulerRayonAdapter::new(WorkersAsked::from(2_u32), NoopInstruments);
    assert_eq!(adapter.workers(), WorkerCount::from(2_u32));
    check(&adapter);

    let via_factory = rayon_factory(WorkersAsked::from(1_u32), NoopInstruments);
    assert_eq!(via_factory.workers(), WorkerCount::from(1_u32));
    check(&via_factory);
}

#[test]
fn on_owner_lands_on_one_thread_and_nested_spread_finishes() {
    let recorder = Recorder::default();
    let adapter = SchedulerRayonAdapter::new(WorkersAsked::from(2_u32), recorder.clone());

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
fn refused_pool_and_panicking_job_preserve_contract() {
    let refused = SchedulerRayonAdapter::refused(
        SchedulerError::Unavailable {
            reason: SchedulerFailure::from(String::from("pool refused")),
        },
        NoopInstruments,
    );
    assert_eq!(refused.workers(), WorkerCount::from(0_u32));
    assert!(matches!(
        refused.spread(vec![1_u32], |_idx, val| val),
        Err(SchedulerError::Unavailable { .. })
    ));
    assert!(matches!(
        refused.on_owner(|| 1_u32),
        Err(SchedulerError::Unavailable { .. })
    ));

    let recorder = Recorder::default();
    let adapter = SchedulerRayonAdapter::new(WorkersAsked::from(2_u32), recorder.clone());
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        drop(adapter.spread(vec![0_u32, 1_u32], |idx, _val| {
            assert_ne!(u32::from(idx), 1_u32, "intentional job panic");
        }));
    }));
    assert!(panicked.is_err(), "job panic must reach caller");
    assert!(
        recorder.snapshot().is_ok(),
        "spans must remain balanced even after job panic"
    );
}
