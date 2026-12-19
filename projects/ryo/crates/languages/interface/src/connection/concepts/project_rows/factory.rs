//! Bind the caller’s recorder for this service.
use super::interface::ProjectRowsServicePort;
use super::service::ProjectRowsService;
use instrumentation::Instruments;

/// Construct a measured service with the selected recorder.
pub fn new<I>(instruments: I) -> impl ProjectRowsServicePort
where
    I: Instruments,
{
    ProjectRowsService::new(instruments)
}
