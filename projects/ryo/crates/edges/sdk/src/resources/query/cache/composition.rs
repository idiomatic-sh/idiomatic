//! Bind the selected cache adapter to the SDK query policy.

use super::interface::CacheEntryServicePort;
use ryo_query::outbound::cache::interface::CacheOutboundPort;

/// Keep the same adapter for reads, writes and retention decisions.
pub(crate) fn build(store: impl CacheOutboundPort) -> impl CacheEntryServicePort {
    super::factory::new(store)
}
