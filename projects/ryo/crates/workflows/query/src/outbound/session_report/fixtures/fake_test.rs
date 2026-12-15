//! Runs the shared `SessionReportOutboundPort` contract and recording proofs against [`SessionReportFake`].
use super::super::contract;
use super::SessionReportFake;

#[test]
fn passes_contract() {
    let fake = SessionReportFake::default();
    contract::check(&fake);
    assert_eq!(
        fake.recorded().len(),
        2_usize,
        "fake must capture both contract tallies"
    );
}
