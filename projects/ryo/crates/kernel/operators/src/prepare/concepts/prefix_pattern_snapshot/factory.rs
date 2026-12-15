//! Bind the prefix pattern snapshot conversion to the caller’s recorder.

use super::interface::PrefixPatternSnapshotServicePort;

/// Keep the selected dependencies for both encoding and restoration.
pub(crate) fn new<I>(instruments: I) -> impl PrefixPatternSnapshotServicePort + Clone
where
    I: instrumentation::Instruments,
{
    super::service::PrefixPatternSnapshotService::new(instruments)
}
