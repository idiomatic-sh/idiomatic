//! Contract and instrumentation proofs for `SessionReportNodeCountersEventAdapter`.
use crate::outbound::session_report::factory as session_report_factory;
use crate::outbound::session_report::fixtures::events::Events;
use crate::outbound::session_report::fixtures::fake::NoopInstruments;
use instrumentation::recording::Recorder;

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = super::factory::new(recorder.clone());
    let events = Events::default();
    events.observe(|| crate::outbound::session_report::fixtures::contract::check(&adapter));
    assert_eq!(
        events.take(),
        [
            "INFO\tryo::node_counters\tmessage=\"run\"\tnodes=0\truns=0",
            "INFO\tryo::node_counters\tmessage=\"run\"\tnodes=25\truns=10",
        ]
    );

    let snapshot = recorder.snapshot().expect("balanced node_counters spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("session_report.round")),
        "recorder must capture session_report.round"
    );

    let via_factory = session_report_factory::node_counters_event(NoopInstruments);
    crate::outbound::session_report::fixtures::contract::check(&via_factory);
}
