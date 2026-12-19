//! Bind the prefix pattern snapshot conversion to the caller’s recorder.
use super::interface::PrefixPatternSnapshotServicePort;
use super::service::PrefixPatternSnapshotService;
use instrumentation::Instruments;

/// Encode and validate compiled conditions and tree patterns with the selected recorder.
pub fn new<I>(instruments: I) -> impl PrefixPatternSnapshotServicePort + Clone
where
    I: Instruments,
{
    PrefixPatternSnapshotService::new(instruments)
}
