//! Contract and inline-execution tests for `SchedulerSequentialAdapter`.
use crate::outbound::scheduler::factory as scheduler_factory;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::SchedulerOutboundPort as _;
use instrumentation::recording::Recorder;
use std::thread;

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = super::factory::new(recorder.clone());
    crate::outbound::scheduler::fixtures::contract::check(&adapter);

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

    let via_factory = scheduler_factory::sequential(NoopInstruments);
    crate::outbound::scheduler::fixtures::contract::check(&via_factory);
}
