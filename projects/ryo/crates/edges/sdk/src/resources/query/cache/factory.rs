//! Bind the selected cache adapter to the SDK query policy.

use super::connections::CacheOpenerServicePort;
use super::entry::CacheEntryService;
use super::interface::CacheEntryServicePort;

/// Keep the same adapter for reads, writes and retention decisions.
pub(crate) fn new(opener: impl CacheOpenerServicePort) -> impl CacheEntryServicePort {
    CacheEntryService::new(opener)
}
