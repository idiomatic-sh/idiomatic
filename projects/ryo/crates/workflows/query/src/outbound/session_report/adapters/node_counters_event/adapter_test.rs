//! Contract and instrumentation proofs for [`SessionReportNodeCountersEventAdapter`].

use super::adapter::SessionReportNodeCountersEventAdapter;
use crate::outbound::session_report::factory::node_counters_event as node_counters_event_factory;
use crate::outbound::session_report::fixtures::contract::check;
use crate::outbound::session_report::fixtures::fake::NoopInstruments;
use instrumentation::recording::Recorder;

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = SessionReportNodeCountersEventAdapter::new(recorder.clone());
    let events = crate::outbound::session_report::fixtures::events::Events::default();
    events.observe(|| check(&adapter));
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

    let via_factory = node_counters_event_factory(NoopInstruments);
    check(&via_factory);
}
