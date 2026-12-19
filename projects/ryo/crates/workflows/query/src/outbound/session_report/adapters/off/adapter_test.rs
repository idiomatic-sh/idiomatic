//! Contract and recorder proofs for `SessionReportOffAdapter`.
use crate::outbound::session_report::fixtures::events::Events;
use instrumentation::recording::Recorder;

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = super::factory::new(recorder.clone());
    let events = Events::default();
    events.observe(|| crate::outbound::session_report::fixtures::contract::check(&adapter));
    assert!(
        events.take().is_empty(),
        "silent reporter emitted a tracing event"
    );

    let snapshot = recorder.snapshot().expect("balanced off spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("session_report.round")),
        "recorder must capture session_report.round"
    );
}
