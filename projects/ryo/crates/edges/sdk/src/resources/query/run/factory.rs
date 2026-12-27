//! Construct `query run` SDK entry services.

use super::entry::{MultiFileRunEntryService, RunEntryService};
#[cfg(test)]
use super::interface::RunEntryServicePort;
use super::interface::{MultiFileRunEntryServicePort, StreamRunEntryServicePort};
#[cfg(test)]
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::interface::StreamingQueryUseCase;
use ryo_query::inbound::use_cases::query::multi_file::MultiFileQueryUseCase;

/// Construct the `query run` SDK entry service around `operation`.
#[cfg(test)]
pub(super) const fn new(operation: impl QueryUseCase) -> impl RunEntryServicePort {
    RunEntryService::new(operation)
}

/// Construct the streaming `query run` SDK entry service around `operation`.
pub(super) const fn new_streaming(
    operation: impl StreamingQueryUseCase,
) -> impl StreamRunEntryServicePort {
    RunEntryService::new(operation)
}

/// Construct the 2-stage multi-file SDK entry service around `operation`.
pub(super) const fn new_multi_file(
    operation: impl MultiFileQueryUseCase,
) -> impl MultiFileRunEntryServicePort {
    MultiFileRunEntryService::new(operation)
}
