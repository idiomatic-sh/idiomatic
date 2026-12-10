//! Session report adapter wiring over `ryo_query`'s session report factories.

use super::types::CheckSessionLineReport;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::{RoundTally, SessionReportPort};
use std::io::{self, Write};

impl<I: Instruments> SessionReportPort
    for CheckSessionLineReport<
        ryo_query::outbound::session_report::factory::CheckSessionLineConnection,
        I,
    >
{
    fn round(&self, tally: &RoundTally) {
        ryo_query::outbound::session_report::factory::check_session_line(
            self.connection.clone(),
            self.instruments.clone(),
        )
        .round(tally);
    }
}

impl<I: Instruments>
    CheckSessionLineReport<
        ryo_query::outbound::session_report::factory::CheckSessionLineConnection,
        I,
    >
{
    /// Formats the recorded `CHECK_SESSION live` summary lines into `writer`.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised by `writer`.
    pub fn write<W>(&self, writer: &mut W) -> io::Result<()>
    where
        W: Write,
    {
        self.connection.write(writer)
    }
}

/// Supplied session-report sink dependencies wired by [`compose`].
pub(crate) struct QueryReportParts<R> {
    /// Concrete session report sink selected by the builder.
    pub(crate) sink: R,
}

/// Wires the session report sink from its supplied parts; it only constructs.
pub(crate) fn compose<R>(parts: QueryReportParts<R>) -> R {
    parts.sink
}

/// Builds the silent session report sink that discards every round tally.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub(crate) fn build_off() -> impl SessionReportPort {
    compose(QueryReportParts {
        sink: ryo_query::outbound::session_report::factory::off(InstrumentsOff),
    })
}

/// Builds an uninstrumented cloneable `CHECK_SESSION live` report sink.
#[must_use = "clone the report handle, pass one clone to Linter::instrumented, and write after the run"]
pub(crate) fn build_check_session_line_silent() -> CheckSessionLineReport<
    ryo_query::outbound::session_report::factory::CheckSessionLineConnection,
    InstrumentsOff,
> {
    build_check_session_line(InstrumentsOff)
}

/// Builds a cloneable `CHECK_SESSION live` report sink instrumented with `kit`.
#[must_use = "clone the report handle, pass one clone to Linter::instrumented, and write after the run"]
pub(crate) fn build_check_session_line<I>(
    kit: I,
) -> CheckSessionLineReport<
    ryo_query::outbound::session_report::factory::CheckSessionLineConnection,
    I,
>
where
    I: Instruments,
{
    compose(QueryReportParts {
        sink: CheckSessionLineReport {
            connection:
                ryo_query::outbound::session_report::factory::CheckSessionLineConnection::new(),
            instruments: kit,
        },
    })
}

/// Builds an uninstrumented tracing `ryo::node_counters` report sink.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub(crate) fn build_node_counters_event_silent() -> impl SessionReportPort {
    build_node_counters_event(InstrumentsOff)
}

/// Builds the tracing `ryo::node_counters` report sink instrumented with `kit`.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub(crate) fn build_node_counters_event<I>(kit: I) -> impl SessionReportPort
where
    I: Instruments,
{
    compose(QueryReportParts {
        sink: ryo_query::outbound::session_report::factory::node_counters_event(kit),
    })
}
