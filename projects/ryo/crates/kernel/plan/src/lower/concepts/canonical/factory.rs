//! Construct the component behind its contract.

use crate::lower::interface::CanonicalServicePort;
use instrumentation::Instruments;

/// Bind all normalization operations to the lowering session's recorder.
pub(crate) fn new(instruments: &impl Instruments) -> impl CanonicalServicePort + Clone {
    super::service::CanonicalService::new(instruments)
}
