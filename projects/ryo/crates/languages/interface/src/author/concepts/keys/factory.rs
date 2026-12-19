//! Bind the caller's recorder for keys.
use super::interface::KeysServicePort;
use super::service::KeysService;
use instrumentation::Instruments;
/// Create the keys service on the selected worker.
pub fn new(instruments: impl Instruments) -> impl KeysServicePort + Clone {
    KeysService::new(instruments)
}
