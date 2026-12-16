//! Select absence probes for the tree and filled relations.
use super::service::SetsFactory;
use crate::stops::concepts::sets::interface::SetsBindingServicePort;
use instrumentation::Instruments;

/// Select read-only probes with the worker's recorder.
pub fn new(instruments: impl Instruments) -> impl SetsBindingServicePort + Clone {
    SetsFactory::new(instruments)
}
