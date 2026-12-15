//! Construct the screen compactor with the selected recorder.

use super::interface::CompactServicePort;
use instrumentation::Instruments;

/// Bind the preparation recorder.
pub(crate) fn new(instruments: impl Instruments) -> impl CompactServicePort + Clone {
    super::service::CompactService::new(instruments)
}
