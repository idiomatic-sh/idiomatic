//! Bind the selected cache specification, workflow backend, and construction meter to the SDK query cache entry.

use super::interface::CacheEntryServicePort;
use super::types::CacheStoreSpec;
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::types::CacheSelection;

/// Keep the same store policy and workflow cache backend for reads, writes and retention decisions.
pub(crate) fn build(
    spec: CacheStoreSpec,
    workflow: CacheSelection,
    memory_meter: impl Instruments,
) -> impl CacheEntryServicePort {
    super::factory::new(spec, workflow, memory_meter)
}
