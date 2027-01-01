//! Passive data types for LPT batch scheduling and deterministic result assembly.

use ryo::query::select::Query;
use ryo_bindings::binding::errors::BindingError;

/// Zero-based index of a rule entry in the original `LoadRequest::entries` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RuleSlot(pub(crate) usize);

/// Source byte length used as the LPT scheduling weight of one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct EntryWeight(pub(crate) usize);

/// Bounded worker thread count selected for a rule batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WorkerTotal(pub(crate) usize);

/// Deterministic LPT work order and worker budget for one batch of entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlannedBatch {
    /// `ScriptEntry` indices ordered descending by weight (ties broken ascending by slot).
    pub(crate) work_order: Vec<RuleSlot>,
    /// Bounded worker thread count (`0` when empty, else `min(entries, MAX_PARALLEL_WORKERS)`).
    pub(crate) worker_count: WorkerTotal,
}

/// Evaluation outcome tagged with its original [`RuleSlot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexedQueryResult {
    /// Original zero-based position in `LoadRequest::entries`.
    pub(crate) slot: RuleSlot,
    /// Produced query or evaluation failure for `slot`.
    pub(crate) outcome: Result<Query, BindingError>,
}

/// Unordered collection of indexed per-slot evaluation outcomes passed into `ScheduleServicePort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexedQueryOutcomes(pub(crate) Vec<IndexedQueryResult>);

/// Deterministically slot-ordered queries returned by `ScheduleServicePort::collect_queries`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OrderedQueries(pub(crate) Vec<Query>);
