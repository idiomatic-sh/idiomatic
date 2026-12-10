//! Contract and recorder proofs for [`SessionReportOffAdapter`].

use super::adapter::SessionReportOffAdapter;
use crate::outbound::session_report::factory::off as off_factory;
use crate::outbound::session_report::fixtures::contract::check;
use crate::outbound::session_report::fixtures::fake::NoopInstruments;
use instrumentation::recording::Recorder;

#[test]
fn passes_contract() {
    let recorder = Recorder::default();
    let adapter = SessionReportOffAdapter::new(recorder.clone());
    check(&adapter);

    let snapshot = recorder.snapshot().expect("balanced off spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("session_report.round")),
        "recorder must capture session_report.round"
    );

    let via_factory = off_factory(NoopInstruments);
    check(&via_factory);
}
