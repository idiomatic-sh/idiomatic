//! Construct the component behind its contract.
use super::interface::RowKeyServicePort;
use super::service::RowKeyService;
use instrumentation::Instruments;
/// Bind the worker's inputs once.
pub(crate) fn new(instruments: impl Instruments) -> impl RowKeyServicePort {
    RowKeyService::new(instruments)
}
