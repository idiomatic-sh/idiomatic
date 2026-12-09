//! Shared behavioral contract that every `SessionReportPort` adapter and fake must pass.

use super::super::interface::SessionReportPort;
use super::super::types::RoundTally;
use crate::outbound::corpus::types::ReadFailure;
use ryo_table::Count;
use std::collections::BTreeMap;

/// Runs the shared `SessionReportPort` contract against any implementation.
pub(crate) fn check(adapter: &impl SessionReportPort) {
    let mut reasons = BTreeMap::new();
    let _: Option<Count> = reasons.insert(
        ReadFailure::from(String::from("missing file")),
        Count::from(1_usize),
    );
    let tally = RoundTally {
        calls: Count::from(2_usize),
        requests: Count::from(4_usize),
        step_runs: Count::from(10_usize),
        nodes_made: Count::from(25_usize),
        reasons,
        ..RoundTally::default()
    };
    adapter.round(&RoundTally::default());
    adapter.round(&tally);
}
