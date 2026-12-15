//! Per-file evaluation view and rule dispatch accumulator types.

use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_visit::types::{FileDemand, GroupKey};
use crate::scan::concepts::rule_dispatch::types::QueuedFrontier;
use crate::scan::types::{FileBytes, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashSet;
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use std::collections::BTreeMap;

/// Immutable per-file inputs bundled for `EvaluationService::run_evaluation_phase`.
pub(super) struct EvalFileView<'a, P, O> {
    /// File request being evaluated.
    pub(super) file: &'a ScanFile<'a, P, O>,
    /// Pre-resolved file demand.
    pub(super) demand: &'a FileDemand,
    /// Raw source bytes (or empty when unreadable/missing).
    pub(super) source_bytes: FileBytes<'a>,
    /// Screening verdicts in enabled-rule order.
    pub(super) verdicts: &'a [Verdict],
}

/// Staged carry batches, queued frontiers, and certified rules produced by dispatching a file's rules.
pub(super) struct DispatchedRules<S>
where
    S: Tables,
{
    /// Staged carry batches keyed by prepared group.
    pub(super) group_batches: BTreeMap<GroupKey, CarryBatch<S>>,
    /// Queued frontiers flushed after carry.
    pub(super) queued_frontiers: Vec<QueuedFrontier>,
    /// Enabled rule indices answered via screen certification.
    pub(super) certified_rules: FxHashSet<Count>,
}
