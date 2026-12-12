//! Public session report sink constructors for [`crate::resources::query::run::types::Linter`].

use super::composition::{
    build_check_session_line, build_check_session_line_silent, build_node_counters_event,
    build_node_counters_event_silent, build_off,
};
use super::connections::connect;
use super::types::{CheckSessionLineReport, NodeCountersEventReport, OffReport, ReportPoint};
// ignore: idiomatic.arch/no-concrete-collaborator-in-core - public SDK edge API names default uninstrumented type parameter
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::outbound::session_report::interface::SessionReportPort;
use std::io::{self, Write};

/// Returns a report sink that discards every round tally.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub fn off() -> OffReport<InstrumentsOff, impl SessionReportPort> {
    build_off()
}

/// Returns a cloneable `CHECK_SESSION live` report sink using silent instrumentation.
#[must_use = "clone the report sink, pass one clone to Linter::instrumented, and write after the run"]
pub fn check_session_line() -> CheckSessionLineReport<InstrumentsOff> {
    build_check_session_line_silent(connect())
}

/// Returns a cloneable `CHECK_SESSION live` report sink instrumented with `kit`.
#[must_use = "clone the report sink, pass one clone to Linter::instrumented, and write after the run"]
pub fn check_session_line_with<I>(kit: I) -> CheckSessionLineReport<I>
where
    I: Instruments,
{
    build_check_session_line(connect(), kit)
}

/// Returns a report sink emitting `ryo::node_counters` tracing events using silent instrumentation.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub fn node_counters_event() -> NodeCountersEventReport<InstrumentsOff, impl SessionReportPort> {
    build_node_counters_event_silent()
}

/// Returns a report sink emitting `ryo::node_counters` tracing events instrumented with `kit`.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub fn node_counters_event_with<I>(kit: I) -> NodeCountersEventReport<I, impl SessionReportPort>
where
    I: Instruments,
{
    build_node_counters_event(kit)
}

impl<I: Instruments> CheckSessionLineReport<I> {
    /// Formats the recorded `CHECK_SESSION live` summary lines into `writer`.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised by `writer`.
    pub fn write<W>(&self, writer: &mut W) -> io::Result<()>
    where
        W: Write,
    {
        self.instruments
            .measure(ReportPoint::Write.into(), || self.connection.write(writer))
    }
}
