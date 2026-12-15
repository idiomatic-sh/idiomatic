//! Configure a measured tree component.
use super::interface::TreeTextServicePort;
use super::service::TreeTextService;
use instrumentation::Instruments;
/// Bind a worker's measurement kit.
pub(crate) fn new(instruments: impl Instruments) -> impl TreeTextServicePort {
    TreeTextService::new(instruments)
}
