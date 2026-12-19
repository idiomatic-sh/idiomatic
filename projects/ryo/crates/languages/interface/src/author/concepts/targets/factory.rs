//! Bind the caller's recorder for targets.
use super::interface::TargetsServicePort;
use super::service::TargetsService;
use instrumentation::Instruments;
/// Create the targets service on the selected worker.
pub fn new(instruments: impl Instruments) -> impl TargetsServicePort + Clone {
    TargetsService::new(instruments)
}
