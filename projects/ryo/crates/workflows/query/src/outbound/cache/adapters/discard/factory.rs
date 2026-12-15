//! Construct the discard adapter behind the cache port.

use super::adapter::CacheDiscardAdapter;
use crate::outbound::cache::interface::CacheOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the discard adapter.
#[must_use = "use the constructed cache port"]
pub(crate) fn new<I>(instruments: I) -> impl CacheOutboundPort
where
    I: Instruments,
{
    CacheDiscardAdapter::new(instruments)
}
