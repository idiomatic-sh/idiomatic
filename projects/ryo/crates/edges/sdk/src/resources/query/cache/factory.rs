//! Bind the selected cache specification, workflow backend, and construction meter to the SDK query cache entry.

use super::entry::CacheEntryService;
use super::interface::CacheEntryServicePort;
use super::types::CacheStoreSpec;
use instrumentation::{Instruments, Off};
use ryo_query::inbound::use_cases::query::types::CacheSelection;

/// Keep the same store policy and workflow cache backend for reads, writes and retention decisions.
pub(crate) fn new(
    spec: CacheStoreSpec,
    workflow: CacheSelection,
    memory_meter: impl Instruments,
) -> impl CacheEntryServicePort {
    let workflow = workflow.open(memory_meter.clone());
    if matches!(spec, CacheStoreSpec::Memory) {
        CacheEntryService::new(spec, workflow, memory_meter)
    } else {
        CacheEntryService::new(spec, workflow, Off)
    }
}
