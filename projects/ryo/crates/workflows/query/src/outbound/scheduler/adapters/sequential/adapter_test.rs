//! Contract and inline-execution tests for `SchedulerSequentialAdapter`.
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::interface::{OwnerRunServicePort as _, SchedulerOutboundPort};
use instrumentation::recording::Recorder;
use std::thread;

/// Helper invoking `on_owner` through the [`SchedulerOutboundPort`] session contract.
fn run_on_owner<S, T, F>(scheduler: &S, work: F) -> Result<T, SchedulerError>
where
    S: SchedulerOutboundPort,
    T: Send,
    F: FnOnce() -> T + Send,
{
    S::OwnerSession::from((scheduler, work)).on_owner()
}

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = super::factory::new(recorder.clone());
    crate::outbound::scheduler::fixtures::contract::check(&adapter);

    let caller = thread::current().id();
    let owner = run_on_owner(&adapter, || thread::current().id()).expect("inline owner");
    assert_eq!(
        owner, caller,
        "sequential on_owner must run on caller thread"
    );

    let snapshot = recorder.snapshot().expect("balanced sequential spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("scheduler.job")),
        "recorder must capture scheduler.job"
    );
}
