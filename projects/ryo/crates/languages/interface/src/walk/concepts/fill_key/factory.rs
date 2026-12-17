//! Use the calling worker's observation kit.
use super::interface::FillKeyServicePort;
use super::service::FillKeyService;
use instrumentation::Instruments;
/// Bind the selector before examining a row request.
pub fn new(instruments: &impl Instruments) -> impl FillKeyServicePort + '_ {
    FillKeyService::new(instruments)
}
