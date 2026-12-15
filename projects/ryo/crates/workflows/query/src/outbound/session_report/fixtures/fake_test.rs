//! Runs the shared `SessionReportOutboundPort` contract and recording proofs against [`SessionReportFake`].
use super::SessionReportFake;

#[test]
fn passes_contract() {
    let fake = SessionReportFake::default();
    crate::outbound::session_report::fixtures::contract::check(&fake);
    assert_eq!(
        fake.recorded().len(),
        2_usize,
        "fake must capture both contract tallies"
    );
}
