//! Bind the prefix pattern snapshot conversion to the caller’s recorder.
use super::interface::PrefixPatternSnapshotServicePort;
use super::service::PrefixPatternSnapshotService;
use instrumentation::Instruments;

/// Keep the selected dependencies for both encoding and restoration.
pub(crate) fn new<I>(instruments: I) -> impl PrefixPatternSnapshotServicePort + Clone
where
    I: Instruments,
{
    PrefixPatternSnapshotService::new(instruments)
}
