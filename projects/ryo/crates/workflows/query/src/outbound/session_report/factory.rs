//! Builds the `session_report` port adapters by constructor injection.

use super::interface::SessionReportOutboundPort;
use instrumentation::Instruments;

pub use super::adapters::check_session_line::connection::CheckSessionLineConnection;

/// Builds the no-op session report adapter that discards every tally.
#[must_use = "use the returned no-op session report adapter as a SessionReportOutboundPort"]
pub fn off<I>(kit: I) -> impl SessionReportOutboundPort
where
    I: Instruments,
{
    super::adapters::off::factory::new(kit)
}

/// Builds the bounded-history `CHECK_SESSION live` session report adapter sharing `connection`.
#[must_use = "use the returned check-session-line adapter as a SessionReportOutboundPort"]
pub fn check_session_line<I>(
    connection: CheckSessionLineConnection,
    kit: I,
) -> impl SessionReportOutboundPort
where
    I: Instruments,
{
    super::adapters::check_session_line::factory::new(connection, kit)
}

/// Builds the tracing session report adapter emitting `ryo::node_counters` info events.
#[must_use = "use the returned node-counters-event adapter as a SessionReportOutboundPort"]
pub fn node_counters_event<I>(kit: I) -> impl SessionReportOutboundPort
where
    I: Instruments,
{
    super::adapters::node_counters_event::factory::new(kit)
}
