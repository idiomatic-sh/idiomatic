//! SDK report handles and round filtering policy.
use super::connections::SessionLineConnection;
use super::interface::ReportEntryServicePort;
use instrumentation::{Instruments, PointName};
use ryo_query::{RoundTally, SessionReportOutboundPort};
use std::io::{Result as IoResult, Write};
use std::ops::Deref;

/// Whether a reporting adapter should receive empty tallies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundPolicy {
    /// Deliver every submitted tally, including empty rounds.
    All,
    /// A zero-call round does not contribute to the session history.
    NonEmpty,
}

/// SDK adapter supplying one session sink to [`crate::query::Linter`].
///
/// [`ReportAdapter::check_session_line`] and [`ReportAdapter::check_session_line_with`] return
/// cloneable adapters that share a bounded history and its formatting connection.
#[derive(Clone, Debug)]
pub struct ReportAdapter<R, W = ()> {
    /// Entry bound to the selected output.
    pub(crate) entry: R,
    /// Session history writer when the sink supports formatting.
    pub(crate) writer: W,
}

impl<R: ReportEntryServicePort> SessionReportOutboundPort for ReportAdapter<R> {
    fn round(&self, tally: &RoundTally) {
        let _delivery = self.entry.report(tally);
    }
}

impl<I: Instruments, R: Deref + Send + Sync> SessionReportOutboundPort
    for ReportAdapter<R, SessionLineWriter<I>>
where
    R::Target: ReportEntryServicePort,
{
    fn round(&self, tally: &RoundTally) {
        let _delivery = self.entry.report(tally);
    }
}

impl<I: Instruments, R> ReportAdapter<R, SessionLineWriter<I>> {
    /// Retain the formatting connection after submitting the session's rounds.
    #[must_use = "write the session history with this handle"]
    pub fn into_writer(self) -> SessionLineWriter<I> {
        self.writer
    }

    /// Format the recorded summary without closing the sink.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised by `writer`.
    pub fn write<W>(&self, writer: &mut W) -> IoResult<()>
    where
        W: Write,
    {
        self.writer.write(writer)
    }
}

/// A write-only handle to the bounded session history shared with its report sink.
#[derive(Clone, Debug)]
pub struct SessionLineWriter<I: Instruments> {
    /// Bounded history recorded by the connected sink.
    pub(crate) connection: SessionLineConnection,
    /// Selected instrumentation for formatting the history.
    pub(crate) instruments: I,
}

/// SDK operations on the retained session history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReportPoint {
    /// Write the caller-visible report.
    Write,
}

impl From<ReportPoint> for PointName {
    fn from(point: ReportPoint) -> Self {
        match point {
            ReportPoint::Write => const { instrumentation::point_literal(super::constants::WRITE) },
        }
    }
}
