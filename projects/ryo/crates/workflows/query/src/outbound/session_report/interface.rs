//! What the `session_report` outbound port promises to the query workflow.

use super::types::{FormattedSessionReport, RoundTally};

/// Consumes per-round session tallies produced by the query workflow.
pub(crate) trait SessionReportOutboundPort: Send + Sync {
    /// Receives one completed round's tally; the adapter buffers, emits, or discards it.
    fn round(&self, tally: &RoundTally);

    /// Formats any buffered session report lines retained by this adapter, or
    /// [`FormattedSessionReport::Silent`] when this adapter does not retain formatted report output.
    fn report(&self) -> FormattedSessionReport;
}
