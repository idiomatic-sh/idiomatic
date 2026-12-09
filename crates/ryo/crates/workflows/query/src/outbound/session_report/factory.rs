//! Builds the `session_report` port adapters by constructor injection.

use super::adapters::check_session_line::adapter::SessionReportCheckSessionLineAdapter;
use super::adapters::node_counters_event::adapter::SessionReportNodeCountersEventAdapter;
use super::adapters::off::adapter::SessionReportOffAdapter;
use super::interface::SessionReportPort;
use instrumentation::Instruments;

pub use super::adapters::check_session_line::connection::CheckSessionLineConnection;

/// Builds the no-op session report adapter that discards every tally.
#[must_use = "use the returned no-op session report adapter as a SessionReportPort"]
pub fn off<I>(kit: I) -> impl SessionReportPort
where
    I: Instruments,
{
    SessionReportOffAdapter::new(kit)
}

/// Builds the bounded-history `CHECK_SESSION live` session report adapter sharing `connection`.
#[must_use = "use the returned check-session-line adapter as a SessionReportPort"]
pub fn check_session_line<I>(
    connection: CheckSessionLineConnection,
    kit: I,
) -> impl SessionReportPort
where
    I: Instruments,
{
    SessionReportCheckSessionLineAdapter::new(connection, kit)
}

/// Builds the tracing session report adapter emitting `ryo::node_counters` info events.
#[must_use = "use the returned node-counters-event adapter as a SessionReportPort"]
pub fn node_counters_event<I>(kit: I) -> impl SessionReportPort
where
    I: Instruments,
{
    SessionReportNodeCountersEventAdapter::new(kit)
}
