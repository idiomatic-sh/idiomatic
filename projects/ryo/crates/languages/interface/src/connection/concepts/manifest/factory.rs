//! Bind the caller’s recorder for this service.
use super::interface::ManifestServicePort;
use super::service::ManifestService;
use instrumentation::Instruments;

/// Construct a measured service with the selected recorder.
pub fn new<I>(instruments: I) -> impl ManifestServicePort
where
    I: Instruments,
{
    ManifestService::new(instruments)
}
