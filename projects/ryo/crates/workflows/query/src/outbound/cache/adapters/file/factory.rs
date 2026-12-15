//! Construct the file adapter behind the cache port.

use super::adapter::CacheFileAdapter;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::CacheLocation;
use instrumentation::Instruments;

/// Bind the caller's inputs to the file adapter.
#[must_use = "use the constructed cache port"]
pub(crate) fn new<I>(location: CacheLocation, instruments: I) -> impl CacheOutboundPort
where
    I: Instruments,
{
    CacheFileAdapter::new(location, instruments)
}
