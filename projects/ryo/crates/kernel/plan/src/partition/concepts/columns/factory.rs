//! Construct the component behind its contract.
use super::interface::ColumnsServicePort;
use super::service::ColumnsService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl ColumnsServicePort {
    ColumnsService::new(instruments)
}
