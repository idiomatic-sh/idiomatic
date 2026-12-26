//! Construct the `query run` SDK entry around an injected workflow.

use super::entry::RunEntryService;
use super::interface::RunEntryServicePort;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Bind a caller-selected `QueryUseCase` into the `query run` SDK entry.
pub(super) const fn new(operation: impl QueryUseCase) -> impl RunEntryServicePort {
    RunEntryService::new(operation)
}
