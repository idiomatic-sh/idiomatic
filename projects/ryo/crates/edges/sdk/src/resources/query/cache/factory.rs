//! Bind the selected cache specification, workflow backend, and construction meter to the SDK query cache entry.

use super::entry::CacheEntryService;
use super::interface::CacheEntryServicePort;
use super::types::CacheStoreSpec;
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Keep the same store policy and workflow cache backend for reads, writes and retention decisions.
pub(crate) fn new(
    spec: CacheStoreSpec,
    workflow: impl QueryUseCase,
    memory_meter: impl Instruments,
) -> impl CacheEntryServicePort {
    CacheEntryService::new(spec, workflow, memory_meter)
}
