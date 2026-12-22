//! Bind a recorder for all file-local matches.
use super::interface::AnchorMatchServicePort;
use super::service::AnchorMatchService;
use instrumentation::Instruments;
/// Select a visitor factory shared by all sources in a worker.
pub fn new(instruments: impl Instruments) -> impl AnchorMatchServicePort {
    AnchorMatchService::new(instruments)
}
