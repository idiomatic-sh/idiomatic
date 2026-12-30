//! Plain data types exchanged across `SchedulerOutboundPort`.

use std::num::NonZeroUsize;

/// Positive parallel worker thread count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WorkerCount(pub(crate) NonZeroUsize);

/// Worker concurrency policy for scheduled batch execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum WorkerPolicy {
    /// Evaluate scheduled items sequentially on one worker thread.
    Single,
    /// Evaluate scheduled items in parallel across `WorkerCount` worker threads.
    Parallel(WorkerCount),
}

/// Zero-based index of one scheduled item in the caller's batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ItemIndex(pub(crate) usize);

/// Estimated source byte length for LPT ordering and in-flight memory budgeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct EstimatedBytes(pub(crate) u64);

/// Soft upper bound on concurrent in-flight source bytes across parallel workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BudgetLimitBytes(pub(crate) u64);

/// One item scheduled for execution with its estimated byte weight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScheduleEntry {
    /// Original zero-based batch index.
    pub(crate) index: ItemIndex,
    /// Estimated byte weight for LPT scheduling and byte budgeting.
    pub(crate) estimated_bytes: EstimatedBytes,
}

/// Complete ordered list of items submitted to `SchedulerOutboundPort::run_batch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SchedulePlan {
    /// Items to execute across the worker pool.
    pub(crate) entries: Vec<ScheduleEntry>,
}

/// Per-item outcome reported back to the scheduler for earliest-error watermark tracking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StepVerdict {
    /// Item completed without a fatal abort; continue stealing work.
    Continue,
    /// Item encountered a fatal error; update earliest-failure watermark.
    Failed,
}

/// Result of initializing one thread-local worker state before draining stolen work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OpenWorkerState<S> {
    /// Worker state initialized cleanly and is ready to step items.
    Ready(S),
    /// Worker state initialization panicked or failed fatally.
    Panicked,
}

/// Ordered per-worker outputs returned by `SchedulerOutboundPort::run_batch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkerOutputs<O>(pub(crate) Vec<O>);
