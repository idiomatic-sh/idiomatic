//! Bounded history buffer type for the `check_session_line` session report adapter.

use crate::outbound::session_report::types::RoundTally;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Bounded per-session history of recorded [`RoundTally`] entries.
#[derive(Debug, Default)]
pub(super) struct TallyBuffer {
    /// Recent tallies capped at [`super::constants::TALLY_BUFFER`].
    pub(super) history: Mutex<VecDeque<RoundTally>>,
}
