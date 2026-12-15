//! Bind the step snapshot conversion to the caller’s recorder.
use super::interface::StepSnapshotServicePort;
use super::service::StepSnapshotService;
use instrumentation::Instruments;

/// Keep the selected dependencies for both encoding and restoration.
pub(crate) fn new<I>(instruments: I) -> impl StepSnapshotServicePort + Clone
where
    I: Instruments,
{
    StepSnapshotService::new(instruments)
}
