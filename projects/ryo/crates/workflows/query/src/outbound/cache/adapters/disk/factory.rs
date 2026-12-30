//! Construct the packed disk warm-cache adapter behind `CacheOutboundPort`.

use super::adapter::CacheDiskAdapter;
use super::settings::CacheDiskSettings;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{CacheLimits, CacheStorage};
use instrumentation::Instruments;

/// Construct a packed disk warm-cache adapter configured with `storage`, `limits`, and `instruments`.
#[must_use = "inject the cache adapter into batch execution"]
pub(crate) fn new<I: Instruments + Send + Sync>(
    storage: CacheStorage,
    limits: CacheLimits,
    instruments: I,
) -> impl CacheOutboundPort + Clone {
    CacheDiskAdapter::new(CacheDiskSettings { storage, limits }, instruments)
}
