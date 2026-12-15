//! Construct the screen compactor with the selected recorder.
use super::interface::CompactServicePort;
use super::service::CompactService;
use instrumentation::Instruments;

/// Bind the preparation recorder.
pub(crate) fn new(instruments: impl Instruments) -> impl CompactServicePort + Clone {
    CompactService::new(instruments)
}
