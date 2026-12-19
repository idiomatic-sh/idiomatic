//! Construct the component behind its contract.
use super::service::CanonicalService;
use crate::lower::concepts::canonical::interface::CanonicalServicePort;
use instrumentation::Instruments;

/// Bind all normalization operations to the lowering session's recorder.
pub fn new(instruments: impl Instruments) -> impl CanonicalServicePort + Clone {
    CanonicalService::new(instruments)
}
