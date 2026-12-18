//! Failures returned by the `scheduler` outbound port.

use super::types::SchedulerFailure;

/// Why a scheduled job set or owner-thread callback could not run.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SchedulerError {
    /// The worker pool could not be built or is unavailable.
    #[error("cannot start workers: {reason}")]
    Unavailable {
        /// Diagnostic text from the underlying pool builder or runtime.
        reason: SchedulerFailure,
    },
    /// No worker was available to execute the requested work.
    #[error("no worker was given to run the jobs on")]
    NoWorkers,
}
