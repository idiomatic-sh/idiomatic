//! Construct the empty adapter behind the query headings port.

use super::adapter::QueryHeadingsEmptyAdapter;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the empty adapter.
#[must_use = "use the constructed query headings port"]
pub(crate) fn new<I>(instruments: I) -> impl QueryHeadingsOutboundPort
where
    I: Instruments,
{
    QueryHeadingsEmptyAdapter::new(instruments)
}
