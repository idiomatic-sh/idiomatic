//! Construct the component behind its contract.
use super::interface::RowLookupServicePort;
use super::service::RowLookupService;
use super::types::IndexSpare;
use instrumentation::Instruments;
/// Bind the worker's inputs once.
pub(crate) fn new(
    instruments: impl Instruments,
    spare: IndexSpare,
) -> impl RowLookupServicePort + AsRef<IndexSpare> {
    RowLookupService::new(instruments, spare)
}
