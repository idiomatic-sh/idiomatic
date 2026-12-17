//! Use the calling worker's observation kit.
use super::interface::WalkServicePort;
use super::service::WalkService;
use instrumentation::Instruments;
/// Bind the selector before examining a row request.
pub fn new(instruments: &impl Instruments) -> impl WalkServicePort + '_ {
    WalkService::new(instruments)
}
