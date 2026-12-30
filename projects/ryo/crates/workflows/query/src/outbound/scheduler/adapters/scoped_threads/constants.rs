//! Bounded state constants for the scoped-threads scheduler adapter.

/// Maximum concurrent in-flight byte budget gates owned by one `SchedulerScopedThreadsAdapter`.
pub(super) const IN_FLIGHT_BUDGET_GATE: usize = 1;
/// Closed instrumentation point literal recorded around one scoped-thread batch execution.
pub(super) const SCHEDULER_RUN_POINT: &str = "query.scheduler_run";
