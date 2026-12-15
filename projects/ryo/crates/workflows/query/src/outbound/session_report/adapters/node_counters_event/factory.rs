//! Construct the node counters event adapter behind the session report port.

use super::adapter::SessionReportNodeCountersEventAdapter;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the node counters event adapter.
#[must_use = "use the constructed session report port"]
pub(crate) fn new<I>(instruments: I) -> impl SessionReportOutboundPort
where
    I: Instruments,
{
    SessionReportNodeCountersEventAdapter::new(instruments)
}
