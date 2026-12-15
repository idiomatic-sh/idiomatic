//! Bind a reporting policy and its caller-selected tally sink.

use super::interface::ReportEntryServicePort;
use super::types::RoundPolicy;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;

/// Keep the same sink and round filter throughout the session.
pub(crate) fn build(
    sink: impl SessionReportOutboundPort,
    policy: RoundPolicy,
) -> impl ReportEntryServicePort {
    super::factory::new(sink, policy)
}
