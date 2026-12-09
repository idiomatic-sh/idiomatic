//! Contract and inline-execution tests for [`SchedulerSequentialAdapter`].

use super::adapter::SchedulerSequentialAdapter;
use crate::outbound::scheduler::factory::sequential as sequential_factory;
use crate::outbound::scheduler::fixtures::contract::check;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::SchedulerPort as _;
use crate::outbound::scheduler::types::WorkerCount;
use instrumentation::recording::Recorder;
use std::thread;

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = SchedulerSequentialAdapter::new(recorder.clone());
    assert_eq!(adapter.workers(), WorkerCount::from(1_u32));
    check(&adapter);

    let caller = thread::current().id();
    let owner = adapter
        .on_owner(|| thread::current().id())
        .expect("inline owner");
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

    let via_factory = sequential_factory(NoopInstruments);
    check(&via_factory);
}
