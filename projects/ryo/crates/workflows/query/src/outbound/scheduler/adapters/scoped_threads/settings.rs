//! Configuration values bound at construction for `SchedulerScopedThreadsAdapter`.

use crate::outbound::scheduler::types::{BudgetLimitBytes, WorkerPolicy};

/// Composition settings governing worker concurrency and in-flight source-byte budgeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SchedulerScopedThreadsSettings {
    /// Worker concurrency strategy (`Single` or `Parallel(n)`).
    pub(super) workers: WorkerPolicy,
    /// Soft cap on concurrent in-flight source bytes across worker threads.
    pub(super) budget_limit: BudgetLimitBytes,
}
