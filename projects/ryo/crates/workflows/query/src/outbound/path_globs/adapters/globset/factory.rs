//! Construct the globset adapter behind the path globs port.

use super::adapter::PathGlobsGlobsetAdapter;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the globset adapter.
#[must_use = "use the constructed path globs port"]
pub(crate) fn new<I>(instruments: I) -> impl PathGlobsOutboundPort
where
    I: Instruments,
{
    PathGlobsGlobsetAdapter::new(instruments)
}
