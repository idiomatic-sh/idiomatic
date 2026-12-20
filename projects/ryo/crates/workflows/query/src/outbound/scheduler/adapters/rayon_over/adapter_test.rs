//! Contract, owner-thread, nested-spread, panic-abort, `WorkersAsked(0)`, and refusal tests for
//! `SchedulerRayonOverAdapter`.
use super::adapter::SchedulerRayonOverAdapter;
use super::connection::OwnedPoolConnection;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::{
    OwnerRunServicePort as _, SchedulerOutboundPort, SpreadRunServicePort as _,
};
use crate::outbound::scheduler::types::ScheduledJobs;
use crate::outbound::scheduler::types::{
    JobNumber, SchedulerFailure, SchedulerPoint, Spread, WorkersAsked,
};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Condvar, Mutex, PoisonError};
use std::time::Duration;
use std::{panic, thread};

/// Helper invoking `spread` through the [`SchedulerOutboundPort`] session contract.
fn run_spread<S, J, T, F>(scheduler: &S, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
where
    S: SchedulerOutboundPort,
    J: Send,
    T: Send,
    F: Fn(JobNumber, J) -> T + Sync,
{
    S::SpreadSession::from((scheduler, work)).spread(ScheduledJobs(jobs))
}

/// Helper invoking `on_owner` through the [`SchedulerOutboundPort`] session contract.
fn run_on_owner<S, T, F>(scheduler: &S, work: F) -> Result<T, SchedulerError>
where
    S: SchedulerOutboundPort,
    T: Send,
    F: FnOnce() -> T + Send,
{
    S::OwnerSession::from((scheduler, work)).on_owner()
}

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

#[test]
fn passes_contract_across_owned_and_default_worker_pools() {
    let fixed = super::factory::new(WorkersAsked::from(2_u32), NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&fixed);

    // WorkersAsked(0) must respect Rayon's default thread count (not clamp to 1 on multi-core).
    let default_pool = super::factory::new(WorkersAsked::from(0_u32), NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&default_pool);
}

#[test]
fn on_owner_lands_on_one_thread_and_nested_spread_finishes() {
    let recorder = Recorder::default();
    let adapter = super::factory::new(WorkersAsked::from(2_u32), recorder.clone());

    let first_owner = run_on_owner(&adapter, || thread::current().id()).expect("first owner");
    let second_owner = thread::scope(|scope| {
        scope
            .spawn(|| run_on_owner(&adapter, || thread::current().id()).expect("second owner"))
            .join()
            .expect("join caller thread")
    });
    assert_eq!(
        first_owner, second_owner,
        "on_owner must always execute on worker zero"
    );

    let nested = run_spread(&adapter, vec![1_u32, 2_u32], |outer, value| {
        let inner = run_spread(&adapter, vec![10_u32, 20_u32], |inner_idx, item| {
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
        run_spread(&refused, vec![1_u32], |_idx, val| val),
        Err(SchedulerError::Unavailable { .. })
    ));
    assert!(matches!(
        run_on_owner(&refused, || 1_u32),
        Err(SchedulerError::Unavailable { .. })
    ));

    let recorder = Recorder::default();
    let notifier = JobLeaveNotifier::new(recorder.clone());
    let adapter = super::factory::new(WorkersAsked::from(2_u32), notifier.clone());
    let executed = AtomicUsize::new(0_usize);
    let start_barrier = Barrier::new(2_usize);
    let jobs: Vec<u32> = (0_u32..200_u32).collect();
    let panicked = panic::catch_unwind(AssertUnwindSafe(|| {
        drop(run_spread(&adapter, jobs, |idx, _val| {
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
