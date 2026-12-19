//! Stable measuring-point, outcome, and count names for the `scheduler` port.

/// Measuring point covering `SchedulerOutboundPort::spread`.
pub(crate) const POINT_SCHEDULER_SPREAD: &[u8] = b"scheduler.spread";

/// Measuring point covering one executed job inside `SchedulerOutboundPort::spread`.
pub(crate) const POINT_SCHEDULER_JOB: &[u8] = b"scheduler.job";

/// Measuring point covering a job executed off the invoking thread.
pub(crate) const POINT_SCHEDULER_OFF_OWNER_JOB: &[u8] = b"scheduler.off_owner_job";

/// Measuring point covering `SchedulerOutboundPort::on_owner`.
pub(crate) const POINT_SCHEDULER_ON_OWNER: &[u8] = b"scheduler.on_owner";

/// Count name for submitted jobs entering `spread`.
pub(crate) const COUNT_JOBS_IN: &[u8] = b"jobs_in";

/// Count name for worker slots activated during `spread`.
pub(crate) const COUNT_WORKERS_OUT: &[u8] = b"workers_out";

/// Outcome name when work completed cleanly.
pub(crate) const OUTCOME_RAN: &[u8] = b"ran";

/// Outcome name when no worker was available to execute work.
pub(crate) const OUTCOME_NO_WORKERS: &[u8] = b"no_workers";

/// Outcome name when the underlying pool was unavailable.
pub(crate) const OUTCOME_UNAVAILABLE: &[u8] = b"unavailable";
