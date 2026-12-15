//! Construct a worker's source grammar summary.
use super::interface::TreeWriteServicePort;
use super::service::TreeWriteService;
use instrumentation::Instruments;
/// Bind the caller's measurements to one writer.
pub(crate) fn new(instruments: impl Instruments) -> impl TreeWriteServicePort {
    TreeWriteService::new(instruments)
}
