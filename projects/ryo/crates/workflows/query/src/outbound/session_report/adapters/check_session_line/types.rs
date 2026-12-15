//! Bounded history buffer and cumulative totals for the `check_session_line` adapter.

use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

/// Whether any round in the session carried more than one call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MultiCallEpoch {
    /// Every recorded round carried at most one call.
    #[default]
    SingleCall,
    /// At least one recorded round carried multiple calls.
    MultiCall,
}

/// Cumulative session-wide totals preserved even as recent per-round snapshots evict past
/// [`super::constants::TALLY_BUFFER`].
#[derive(Clone, Debug, Default)]
pub(super) struct CumulativeSessionTotals {
    /// Total rounds observed across the whole session.
    pub(super) rounds: Count,
    /// Cumulative call count across all rounds.
    pub(super) calls: Count,
    /// Cumulative request count across all rounds.
    pub(super) requests: Count,
    /// Cumulative refused call count across all rounds.
    pub(super) refused: Count,
    /// Whether any round carried more than one call.
    pub(super) multi_call_epoch: MultiCallEpoch,
    /// Cumulative refusal counts keyed by failure reason across all rounds.
    pub(super) reasons: BTreeMap<SessionFailureReason, Count>,
}

/// Bounded per-session history of recorded [`RoundTally`] entries plus cumulative totals.
#[derive(Debug, Default)]
pub(super) struct TallyBuffer {
    /// Recent tallies capped at [`super::constants::TALLY_BUFFER`].
    pub(super) history: Mutex<VecDeque<RoundTally>>,
    /// Cumulative totals across all rounds recorded in this session.
    pub(super) cumulative: Mutex<CumulativeSessionTotals>,
}
