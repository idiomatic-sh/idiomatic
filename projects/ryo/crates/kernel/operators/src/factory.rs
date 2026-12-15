//! Compose the prepared plan format and its shared value pools.

use crate::SnapshotServicePort;
use crate::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, snapshot, step_snapshot};

/// Bind both directions of the prepared plan format to the caller's recorder.
/// The graph and prefix codecs share the same step and pool conversion policy.
#[must_use = "use the configured plan codec to snapshot or restore a program"]
pub fn new<I>(instruments: I) -> impl SnapshotServicePort + Clone + Send + Sync
where
    I: instrumentation::Instruments,
{
    let steps = step_snapshot::factory::new(instruments.clone());
    let patterns = prefix_pattern_snapshot::factory::new(instruments.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, instruments.clone());
    snapshot::factory::new(steps, prefixes, instruments)
}
