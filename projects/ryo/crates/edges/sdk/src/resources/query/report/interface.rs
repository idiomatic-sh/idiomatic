//! Submit a completed query round to the configured reporting policy.

use super::types::{ReportAdapter, RoundTally, SessionLineWriter, SessionReportBytes};
use std::io::Result as IoResult;

/// A session report entry bound to one reporting mode and round filter.
pub trait ReportEntryServicePort: Clone + Send + Sync {
    /// Forward a round to the selected sink unless its policy excludes the round.
    fn report(&self, tally: &RoundTally) -> ReportDelivery;

    /// Render any retained `CHECK_SESSION live` summary lines into a UTF-8 byte buffer.
    fn render_lines(&self) -> SessionReportBytes;
}

/// Result of applying the entry's round filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportDelivery {
    /// The tally was passed to the selected sink.
    Forwarded,
    /// The policy excluded an empty tally.
    Filtered,
}

impl<R: ReportEntryServicePort, W> ReportAdapter<R, W> {
    /// Submit one completed round tally through this report adapter.
    pub fn round(&self, tally: &RoundTally) {
        let _delivery = self.entry.report(tally);
    }
}

impl<R, W: ReportEntryServicePort> ReportAdapter<R, SessionLineWriter<W>> {
    /// Format the recorded summary into `out` without closing the sink.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised while writing to `out`.
    pub fn write(&self, out: &mut SessionReportBytes) -> IoResult<()> {
        self.writer.write(out)
    }
}

impl<R: ReportEntryServicePort> SessionLineWriter<R> {
    /// Formats the recorded `CHECK_SESSION live` summary lines into `out`.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised while writing to `out`.
    pub fn write(&self, out: &mut SessionReportBytes) -> IoResult<()> {
        let bytes = self.entry.render_lines();
        out.0.extend_from_slice(&bytes.0);
        Ok(())
    }
}
