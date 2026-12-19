//! Bind the selected cache specification and instruments to the SDK query cache entry.

use super::entry::CacheEntryService;
use super::interface::CacheEntryServicePort;
use super::types::CacheStoreSpec;
use instrumentation::Instruments;

/// Keep the same store policy and instruments for reads, writes and retention decisions.
pub(crate) fn new(
    spec: CacheStoreSpec,
    memory_meter: impl Instruments,
    instruments: impl Instruments,
) -> impl CacheEntryServicePort {
    CacheEntryService::new(spec, memory_meter, instruments)
}
