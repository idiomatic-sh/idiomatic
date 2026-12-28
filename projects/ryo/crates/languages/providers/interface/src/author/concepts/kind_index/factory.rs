//! Bind the caller's recorder for kind indexing.
use super::interface::KindIndexServicePort;
use super::service::KindIndexService;
use instrumentation::Instruments;
/// Create the kind indexing service on the selected worker.
pub fn new(instruments: impl Instruments) -> impl KindIndexServicePort + Clone {
    KindIndexService::new(instruments)
}
