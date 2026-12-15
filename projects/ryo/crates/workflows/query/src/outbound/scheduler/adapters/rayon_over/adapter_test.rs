//! Contract, owner-thread, nested-spread, panic-abort, `WorkersAsked(0)`, and refusal tests for
//! `SchedulerRayonOverAdapter`.
use super::connection::OwnedPoolConnection;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::factory as scheduler_factory;
use crate::outbound::scheduler::factory::SharedPoolConnection;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::SchedulerOutboundPort as _;
use crate::outbound::scheduler::types::{SchedulerFailure, SchedulerPoint, WorkersAsked};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Condvar, Mutex, PoisonError};
use std::time::Duration;
use std::{panic, thread};

/// Test [`Instruments`] wrapper that forwards to [`Recorder`] and notifies a condvar whenever
/// `scheduler.job` leaves (after `AbortOnUnwind` has already set the abort flag on panic).
#[derive(Clone)]
struct JobLeaveNotifier {
    recorder: Recorder,
    state: Arc<(Mutex<usize>, Condvar)>,
}

impl JobLeaveNotifier {
    fn new(recorder: Recorder) -> Self {
        Self {
            recorder,
            state: Arc::new((Mutex::new(0_usize), Condvar::new())),
        }
    }

    fn wait_for_leave(&self, expected: usize) {
        let (lock, ready) = &*self.state;
        let guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let _res = ready
            .wait_timeout_while(guard, Duration::from_secs(5_u64), |count| *count < expected)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

impl Instruments for JobLeaveNotifier {
    type Start = (PointName, <Recorder as Instruments>::Start);

    fn enter(&self, point: PointName) -> Self::Start {
        (point, self.recorder.enter(point))
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let (point, inner) = start;
        self.recorder.leave(inner, counts);
        if point == PointName::from(SchedulerPoint::Job) {
            let (lock, ready) = &*self.state;
            let mut count = lock.lock().unwrap_or_else(PoisonError::into_inner);
            *count = count.saturating_add(1_usize);
            ready.notify_all();
        }
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.recorder.outcome(point, outcome);
    }
}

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
    let adapter = super::factory::new(pool, NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&adapter);

    let via_owned = scheduler_factory::rayon(WorkersAsked::from(2_u32), NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&via_owned);

    // WorkersAsked(0) must respect Rayon's default thread count (not clamp to 1 on multi-core).
    let shared_default = SharedPoolConnection::new(WorkersAsked::from(0_u32));
    let via_default = scheduler_factory::rayon_over(shared_default, NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&via_default);

    let shared_two = SharedPoolConnection::new(WorkersAsked::from(2_u32));
    let via_shared = scheduler_factory::rayon_over(shared_two, NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&via_shared);
}

#[test]
fn on_owner_lands_on_one_thread_and_nested_spread_finishes() {
    let recorder = Recorder::default();
    let adapter = super::factory::new(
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
    let refused = super::factory::new(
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
    let notifier = JobLeaveNotifier::new(recorder.clone());
    let adapter = super::factory::new(
        OwnedPoolConnection::new(WorkersAsked::from(2_u32)),
        notifier.clone(),
    );
    let executed = AtomicUsize::new(0_usize);
    let start_barrier = Barrier::new(2_usize);
    let jobs: Vec<u32> = (0_u32..200_u32).collect();
    let panicked = panic::catch_unwind(AssertUnwindSafe(|| {
        drop(adapter.spread(jobs, |idx, _val| {
            let _prev = executed.fetch_add(1_usize, Ordering::AcqRel);
            let job_id = u32::from(idx);
            if job_id == 0_u32 {
                let _wait = start_barrier.wait();
                panic!("intentional job panic");
            }
            if job_id == 1_u32 {
                let _wait = start_barrier.wait();
                // Wait until job 0 has unwound past AbortOnUnwind and left scheduler.job.
                notifier.wait_for_leave(1_usize);
            }
        }));
    }));
    let panic_payload = panicked.expect_err("job panic must reach caller");
    assert!(
        panic_payload.downcast_ref::<&str>().is_some()
            || panic_payload.downcast_ref::<String>().is_some(),
        "propagated job panic must carry a message"
    );
    assert_eq!(
        executed.load(Ordering::Acquire),
        2_usize,
        "abort flag must deterministically stop sibling worker from pulling job 2..200 after job 0 panics"
    );
    let snapshot = recorder
        .snapshot()
        .expect("spans must remain balanced even after job panic");
    assert!(
        !snapshot.threads.is_empty(),
        "scheduler must record instrumentation points"
    );
}
