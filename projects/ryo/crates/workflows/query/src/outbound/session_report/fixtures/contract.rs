//! Shared behavioral contract that every `SessionReportOutboundPort` adapter and fake must pass.

use super::super::interface::SessionReportOutboundPort;
use super::super::types::{RoundTally, SessionFailureReason, SessionReportText};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Runs the shared `SessionReportOutboundPort` contract against any implementation.
pub(crate) fn check(adapter: &impl SessionReportOutboundPort) {
    let mut reasons = BTreeMap::new();
    let prev = reasons.insert(
        SessionFailureReason::from(String::from("missing file\ninjected")),
        Count::from(1_usize),
    );
    assert!(prev.is_none(), "distinct reason key inserted once");
    let tally = RoundTally {
        calls: Count::from(2_usize),
        requests: Count::from(4_usize),
        step_runs: Count::from(10_usize),
        nodes_made: Count::from(25_usize),
        reasons,
        ..RoundTally::default()
    };
    assert_eq!(usize::from(tally.calls), 2_usize);
    assert_eq!(usize::from(tally.requests), 4_usize);
    assert_eq!(tally.reasons.len(), 1_usize);
    adapter.round(&RoundTally::default());
    adapter.round(&tally);
    let first_report: Option<SessionReportText> = adapter.report();
    let second_report: Option<SessionReportText> = adapter.report();
    assert_eq!(
        first_report, second_report,
        "SessionReportOutboundPort::report must be repeatable without draining retained tallies"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
