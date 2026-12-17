//! Bind the caller’s recorder for this service.
use super::interface::VocabularyServicePort;
use super::service::VocabularyService;
use instrumentation::Instruments;

/// Construct a measured service with the selected recorder.
pub fn new<I: Instruments>(instruments: I) -> impl VocabularyServicePort {
    VocabularyService::new(instruments)
}
