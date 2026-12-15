//! Bind the snapshot conversion to the caller’s recorder.

use super::interface::SnapshotServicePort;
use crate::prepare::concepts::prefix_snapshot::interface::PrefixSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::interface::StepSnapshotServicePort;

/// Keep the selected dependencies for both encoding and restoration.
pub(crate) fn new<S, P, I>(
    steps: S,
    prefixes: P,
    instruments: I,
) -> impl SnapshotServicePort + Clone
where
    S: StepSnapshotServicePort + Clone,
    P: PrefixSnapshotServicePort + Clone,
    I: instrumentation::Instruments,
{
    super::service::SnapshotService::new(steps, prefixes, instruments)
}
