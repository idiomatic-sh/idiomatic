//! Construct the component behind its contract.
use super::interface::RowKeyServicePort;
use super::service::RowKeyService;
/// Bind the worker's inputs once.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl RowKeyServicePort {
    RowKeyService::new(instruments)
}
