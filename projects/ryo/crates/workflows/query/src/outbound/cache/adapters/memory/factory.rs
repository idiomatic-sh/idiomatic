//! Construct the memory adapter behind the cache port.

use super::adapter::CacheMemoryAdapter;
use crate::outbound::cache::interface::CacheOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the memory adapter.
#[must_use = "use the constructed cache port"]
pub(crate) fn new<I>(instruments: I) -> impl CacheOutboundPort
where
    I: Instruments,
{
    CacheMemoryAdapter::new(instruments)
}
