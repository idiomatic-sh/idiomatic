//! Submit a completed query round to the configured reporting policy.

use ryo_query::outbound::session_report::types::RoundTally;

/// A session report entry bound to one tally sink.
pub trait ReportEntryServicePort: Send + Sync {
    /// Forward a round to the selected sink unless its policy excludes the round.
    fn report(&self, tally: &RoundTally) -> ReportDelivery;
}

/// Result of applying the entry's round filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportDelivery {
    /// The tally was passed to the selected sink.
    Forwarded,
    /// The policy excluded an empty tally.
    Filtered,
}
