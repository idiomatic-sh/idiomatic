//! Bind the terms reader to the caller's recorder.
use super::interface::TermsServicePort;
use super::service::TermsService;
use instrumentation::Instruments;

/// Construct the measured terms reader.
pub(crate) fn new(instruments: impl Instruments) -> impl TermsServicePort + Clone + Send + Sync {
    TermsService::new(instruments)
}
