//! Session report adapter wiring over `ryo_query`'s session report factories.

use super::connections::QueryReportConnections;
use super::schemas::read as read_round_count;
use super::types::{CheckSessionLineReport, NodeCountersEventReport, OffReport, RoundPresence};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::{RoundTally, SessionReportPort};
use std::io::{self, Write};

impl<I: Instruments> SessionReportPort for CheckSessionLineReport<I> {
    fn round(&self, tally: &RoundTally) {
        if matches!(read_round_count(tally.calls), RoundPresence::Zero) {
            return;
        }
        ryo_query::outbound::session_report::factory::check_session_line(
            self.connection.inner(),
            self.instruments.clone(),
        )
        .round(tally);
    }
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
pub(crate) fn build_off() -> OffReport<InstrumentsOff, impl SessionReportPort> {
    OffReport {
        inner: compose(QueryReportParts {
            sink: ryo_query::outbound::session_report::factory::off(InstrumentsOff),
        }),
        kit: PhantomData,
    }
}

/// Builds an uninstrumented cloneable `CHECK_SESSION live` report sink.
#[must_use = "clone the report handle, pass one clone to Linter::instrumented, and write after the run"]
pub(crate) fn build_check_session_line_silent(
    connections: QueryReportConnections,
) -> CheckSessionLineReport<InstrumentsOff> {
    build_check_session_line(connections, InstrumentsOff)
}

/// Builds a cloneable `CHECK_SESSION live` report sink instrumented with `kit`.
#[must_use = "clone the report handle, pass one clone to Linter::instrumented, and write after the run"]
pub(crate) fn build_check_session_line<I>(
    connections: QueryReportConnections,
    kit: I,
) -> CheckSessionLineReport<I>
where
    I: Instruments,
{
    compose(QueryReportParts {
        sink: CheckSessionLineReport {
            connection: connections.into_session_line(),
            instruments: kit,
        },
    })
}

/// Builds an uninstrumented tracing `ryo::node_counters` report sink.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub(crate) fn build_node_counters_event_silent()
-> NodeCountersEventReport<InstrumentsOff, impl SessionReportPort> {
    build_node_counters_event(InstrumentsOff)
}

/// Builds the tracing `ryo::node_counters` report sink instrumented with `kit`.
#[must_use = "pass the session report sink into Linter::instrumented"]
pub(crate) fn build_node_counters_event<I>(
    kit: I,
) -> NodeCountersEventReport<I, impl SessionReportPort>
where
    I: Instruments,
{
    NodeCountersEventReport {
        inner: compose(QueryReportParts {
            sink: ryo_query::outbound::session_report::factory::node_counters_event(kit),
        }),
        kit: PhantomData,
    }
}
