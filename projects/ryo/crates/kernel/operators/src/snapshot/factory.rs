//! Bind the snapshot conversion to the caller’s recorder.
use super::interface::SnapshotServicePort;
use super::service::SnapshotService;
use crate::prepare::concepts::prefix_snapshot::interface::PrefixSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::interface::StepSnapshotServicePort;
use instrumentation::Instruments;

/// Use the selected step and prefix services for both directions of the prepared plan format.
///
/// ```
/// use instrumentation::Off;
/// use ryo_operators::snapshot;
/// use ryo_operators::prepare::concepts::{
///     prefix_pattern_snapshot, prefix_snapshot, step_snapshot,
/// };
/// use ryo_operators::snapshot::interface::SnapshotServicePort;
///
/// fn codec() -> impl SnapshotServicePort {
///     let steps = step_snapshot::factory::new(Off);
///     let patterns = prefix_pattern_snapshot::factory::new(Off);
///     let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, Off);
///     snapshot::factory::new(steps, prefixes, Off)
/// }
/// let codec = codec();
/// let plan = ryo_operators::prepare::types::PreparedProgram::default();
/// let saved = codec.snapshot_prepared(&plan);
/// assert!(codec.restore_prepared(saved).is_ok());
/// ```
///
/// The implementation stays private to the snapshot component.
///
/// ```compile_fail,E0603
/// use ryo_operators::snapshot::service::SnapshotService;
/// ```
pub fn new<S, P, I>(steps: S, prefixes: P, instruments: I) -> impl SnapshotServicePort + Clone
where
    S: StepSnapshotServicePort + Clone,
    P: PrefixSnapshotServicePort + Clone,
    I: Instruments,
{
    SnapshotService::new(steps, prefixes, instruments)
}
