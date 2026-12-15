//! What the `session_report` outbound port promises to the query workflow.

use super::types::RoundTally;

/// Consumes per-round session tallies produced by the query workflow.
pub trait SessionReportOutboundPort: Send + Sync {
    /// Receives one completed round's tally; the adapter buffers, emits, or discards it.
    fn round(&self, tally: &RoundTally);
}
