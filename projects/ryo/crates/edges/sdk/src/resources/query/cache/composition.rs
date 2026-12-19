//! Bind the selected cache specification and instruments to the SDK query cache entry.

use super::interface::CacheEntryServicePort;
use super::types::CacheStoreSpec;
use instrumentation::Instruments;

/// Keep the same store policy and instruments for reads, writes and retention decisions.
pub(crate) fn build(
    spec: CacheStoreSpec,
    memory_meter: impl Instruments,
    instruments: impl Instruments,
) -> impl CacheEntryServicePort {
    super::factory::new(spec, memory_meter, instruments)
}
