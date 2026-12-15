//! Bind the terms reader to the caller's recorder.
use super::interface::TermsServicePort;
use super::service::VocabularyReader;
use instrumentation::Instruments;

/// Construct the measured terms reader.
pub(crate) fn new(instruments: impl Instruments) -> impl TermsServicePort + Clone + Send + Sync {
    VocabularyReader::new(instruments)
}
