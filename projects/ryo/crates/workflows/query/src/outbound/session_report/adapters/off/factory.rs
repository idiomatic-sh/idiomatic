//! Construct the off adapter behind the session report port.

use super::adapter::SessionReportOffAdapter;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the off adapter.
#[must_use = "use the constructed session report port"]
pub(crate) fn new<I>(instruments: I) -> impl SessionReportOutboundPort
where
    I: Instruments,
{
    SessionReportOffAdapter::new(instruments)
}
