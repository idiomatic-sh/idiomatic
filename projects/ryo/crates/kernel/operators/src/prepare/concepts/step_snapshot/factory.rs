//! Bind the step snapshot conversion to the caller’s recorder.
use super::interface::StepSnapshotServicePort;
use super::service::StepSnapshotService;
use instrumentation::Instruments;

/// Encode and validate prepared nodes with the selected recorder.
pub fn new<I>(instruments: I) -> impl StepSnapshotServicePort + Clone
where
    I: Instruments,
{
    StepSnapshotService::new(instruments)
}
