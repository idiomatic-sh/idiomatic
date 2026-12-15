//! Construct the component behind its contract.
use super::interface::RowLookupServicePort;
use super::service::RowLookupService;
/// Bind the worker's inputs once.
pub(crate) fn new(
    instruments: impl instrumentation::Instruments,
    spare: super::types::IndexSpare,
) -> impl RowLookupServicePort + AsRef<super::types::IndexSpare> {
    RowLookupService::new(instruments, spare)
}
