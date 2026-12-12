//! Recorded input at the session report port for a completed corpus round.
use ryo_query::outbound::session_report::types::RoundTally;
use ryo_replay::{Capture, ReplayError};
use serde::Deserialize;

/// The two counter fields captured before the historical reporter consumed the tally.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Counters {
    /// Executed plan steps in the recorded round.
    step_runs: usize,
    /// Constructed nodes in the recorded round.
    nodes_made: usize,
}

/// Decode the two fields observed by the node counter event adapter.
pub(crate) fn load(capture: &Capture) -> Result<RoundTally, ReplayError> {
    let counters: Counters = serde_json::from_slice(capture.file("session-counters.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(RoundTally {
        step_runs: counters.step_runs.into(),
        nodes_made: counters.nodes_made.into(),
        ..RoundTally::default()
    })
}
