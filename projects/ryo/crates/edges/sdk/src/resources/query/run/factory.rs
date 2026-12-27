//! Construct SDK query entries around injected workflows.

use super::entry::{MultiFileRunEntryService, RunEntryService};
use super::interface::{MultiFileRunEntryServicePort, RunEntryServicePort};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::multi_file::MultiFileQueryUseCase;

/// Bind a caller-selected `QueryUseCase` into the `query run` SDK entry.
pub(super) const fn new(operation: impl QueryUseCase) -> impl RunEntryServicePort {
    RunEntryService::new(operation)
}

/// Bind a caller-selected `MultiFileQueryUseCase` into the multi-file SDK entry.
pub(super) const fn new_multi_file(
    operation: impl MultiFileQueryUseCase,
) -> impl MultiFileRunEntryServicePort {
    MultiFileRunEntryService::new(operation)
}
