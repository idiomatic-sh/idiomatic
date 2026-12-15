//! Bind the step snapshot conversion to the caller’s recorder.

use super::interface::StepSnapshotServicePort;

/// Keep the selected dependencies for both encoding and restoration.
pub(crate) fn new<I>(instruments: I) -> impl StepSnapshotServicePort + Clone
where
    I: instrumentation::Instruments,
{
    super::service::StepSnapshotService::new(instruments)
}
