//! Bind the selected cache adapter to the SDK query policy.

use super::entry::CacheEntryService;
use super::interface::CacheEntryServicePort;
use ryo_query::outbound::cache::interface::CacheOutboundPort;

/// Keep the same adapter for reads, writes and retention decisions.
pub(crate) fn new(store: impl CacheOutboundPort) -> impl CacheEntryServicePort {
    CacheEntryService::new(store)
}
