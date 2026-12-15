//! Bind the prefix snapshot conversion to the caller’s recorder.

use super::interface::PrefixSnapshotServicePort;
use crate::prepare::concepts::prefix_pattern_snapshot::interface::PrefixPatternSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::interface::StepSnapshotServicePort;

/// Keep the selected dependencies for both encoding and restoration.
pub(crate) fn new<S, P, I>(
    steps: S,
    patterns: P,
    instruments: I,
) -> impl PrefixSnapshotServicePort + Clone
where
    S: StepSnapshotServicePort + Clone,
    P: PrefixPatternSnapshotServicePort + Clone,
    I: instrumentation::Instruments,
{
    super::service::PrefixSnapshotService::new(steps, patterns, instruments)
}
