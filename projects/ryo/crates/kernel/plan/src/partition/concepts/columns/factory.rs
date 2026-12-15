//! Construct the component behind its contract.
use super::interface::ColumnsServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl ColumnsServicePort {
    super::service::ColumnsService::new(instruments)
}
