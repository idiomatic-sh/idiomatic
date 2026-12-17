//! Bind the caller’s recorder for this service.
use super::interface::ProjectRowsServicePort;
use super::service::ProjectRowsService;
use instrumentation::Instruments;

/// Construct a measured service with the selected recorder.
pub fn new<I: Instruments>(instruments: I) -> impl ProjectRowsServicePort {
    ProjectRowsService::new(instruments)
}
