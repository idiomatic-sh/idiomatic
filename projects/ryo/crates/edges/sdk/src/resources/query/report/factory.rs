//! Bind a reporting policy and its caller-selected tally sink.

use super::entry::ReportEntryService;
use super::interface::ReportEntryServicePort;
use super::types::RoundPolicy;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;

/// Keep the same sink and round filter throughout the session.
pub(crate) fn new(
    sink: impl SessionReportOutboundPort,
    policy: RoundPolicy,
) -> impl ReportEntryServicePort {
    ReportEntryService::new(sink, policy)
}
