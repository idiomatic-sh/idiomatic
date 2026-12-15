//! Per-file evaluation view and rule dispatch accumulator types.

use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_visit::types::{FileDemand, GroupKey, ScanScratch};
use crate::scan::concepts::outcomes::types::FileAnswers;
use crate::scan::concepts::rule_dispatch::types::QueuedFrontier;
use crate::scan::types::{FileBytes, ScanFile};
use crate::screen::types::Verdict;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use std::collections::BTreeMap;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub(crate) struct WorkerFile<'a, 's, S, L, H, P, O, I, X>
where
    S: Tables,
{
    /// File request being scanned.
    pub(crate) file: ScanFile<'a, P, O>,
    /// Pre-resolved file demand borrowed directly from the worker's interned selection cache.
    pub(crate) demand: &'a FileDemand,
    /// Active worker scratch.
    pub(crate) scratch: &'a mut ScanScratch<'s, S, L, H, (), I>,
    /// Destination outcomes buffer.
    pub(crate) findings: &'a mut FileAnswers<S>,
    /// Cross-file sink for this delivery.
    pub(crate) sink: &'a mut X,
}

impl<S, L, H, P, O, I, X> Debug for WorkerFile<'_, '_, S, L, H, P, O, I, X>
where
    I: Instruments,
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.file)
            .finish_non_exhaustive()
    }
}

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
