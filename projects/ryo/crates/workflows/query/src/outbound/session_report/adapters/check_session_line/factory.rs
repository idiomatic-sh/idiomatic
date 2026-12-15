//! Construct the check session line adapter behind the session report port.

use super::adapter::SessionReportCheckSessionLineAdapter;
use super::connection::CheckSessionLineConnection;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the check session line adapter.
#[must_use = "use the constructed session report port"]
pub(crate) fn new<I>(
    connection: CheckSessionLineConnection,
    instruments: I,
) -> impl SessionReportOutboundPort
where
    I: Instruments,
{
    SessionReportCheckSessionLineAdapter::new(connection, instruments)
}
