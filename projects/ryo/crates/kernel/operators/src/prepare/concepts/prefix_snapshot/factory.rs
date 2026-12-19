//! Bind the prefix snapshot conversion to the caller’s recorder.
use super::interface::PrefixSnapshotServicePort;
use super::service::PrefixSnapshotService;
use crate::prepare::concepts::prefix_pattern_snapshot::interface::PrefixPatternSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::interface::StepSnapshotServicePort;
use instrumentation::Instruments;

/// Share the step pools and pattern codec when encoding and restoring a prefix.
pub fn new<S, P, I>(steps: S, patterns: P, instruments: I) -> impl PrefixSnapshotServicePort + Clone
where
    S: StepSnapshotServicePort + Clone,
    P: PrefixPatternSnapshotServicePort + Clone,
    I: Instruments,
{
    PrefixSnapshotService::new(steps, patterns, instruments)
}
