//! Per-file evaluation view types.

use crate::file_visit::types::{FileDemand, GroupKey, ScanScratch, ScanScratchCore};
use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_relations::types::NamedReadResult;
use crate::scan::concepts::outcomes::types::QueuedFrontier;
use crate::scan::concepts::rule_dispatch::types::PopulatedLayouts;
use crate::scan::concepts::rule_eval::types::LentFileLoan;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{CarriedBlock, FileAnswers, FileBytes, ScanCounters, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::run::interface::RunServicePort;
use ryo_relations::description::types::LanguageName;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;

/// Whether the current open file activates more than one prepared group for the language.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadSharing {
    /// Only zero or one prepared group is active for this language.
    Single,
    /// Two or more prepared groups share this language and require cross-group fact cache sync.
    Multiple,
}

/// Whether enabled rules visit each prepared group's bindings in strictly ascending order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingOrder {
    /// Every group's bindings appear in strictly ascending dense order.
    Canonical,
    /// At least one group's bindings repeat or appear out of dense order.
    NonCanonical,
}

/// Immutable per-file inputs bundled for `EvaluationService::run_evaluation_phase`.
pub(super) struct EvalFileView<'a> {
    /// File request being evaluated.
    pub(super) file: &'a ScanFile<'a>,
    /// Pre-resolved file demand.
    pub(super) demand: &'a FileDemand,
    /// Raw source bytes (or empty when unreadable/missing).
    pub(super) source_bytes: FileBytes<'a>,
    /// Screening verdicts in enabled-rule order.
    pub(super) verdicts: &'a [Verdict],
}

/// Session state borrowing the worker scratch, sink, project policies, and fact loan for one file.
pub(super) struct EvalSessionState<'a, 's, 'f, S, L, I, X, Exec, P, O, F>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Borrowed per-worker scratch buffers and group caches.
    pub(super) scratch: &'a mut ScanScratch<'s, S, L, (), I, Exec>,
    /// Borrowed cross-file carry and frontier sink.
    pub(super) sink: &'a mut X,
    /// Project table providers for selected layouts.
    pub(super) projects: &'a [P],
    /// File observation adapter for project layout reads.
    pub(super) file_project: &'a O,
    /// Language file loan (`Lent`) or absence (`Absent`) for this file visit.
    pub(super) lent: LentFileLoan<'f, F>,
}

/// Active per-file evaluation state holding all borrowed worker, sink, and dispatch outputs.
pub(super) struct EvalPhaseState<'a, 's, 'f, S, L, X, Exec, P, O, F, A>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Borrowed per-worker core buffers and group caches.
    pub(super) core: &'a mut ScanScratchCore<'s, S, L, Exec>,
    /// Borrowed cross-file carry and frontier sink.
    pub(super) sink: &'a mut X,
    /// Project table providers for selected layouts.
    pub(super) projects: &'a [P],
    /// File observation adapter for project layout reads.
    pub(super) file_project: &'a O,
    /// Language file loan (`Lent`) or absence (`Absent`) for this file visit.
    pub(super) lent: LentFileLoan<'f, F>,
    /// Per-file answer collector.
    pub(super) findings: &'a mut FileAnswers<A>,
    /// Per-file evaluation and reset counters.
    pub(super) counters: ScanCounters,
    /// Staged carry batches keyed by prepared group.
    pub(super) group_batches: BTreeMap<GroupKey, CarryBatch<S::Table>>,
    /// Monotonic block counter across carried groups.
    pub(super) next_block: CarriedBlock,
    /// Pending frontiers flushed after carry.
    pub(super) queued_frontiers: Vec<QueuedFrontier>,
    /// Rule indices certified via the fast path during this file evaluation.
    pub(super) certified_rules: FxHashSet<Count>,
    /// Whether syntax recovery left the file incomplete.
    pub(super) syntax_rejected: Presence,
    /// Producing language name for this file.
    pub(super) language_name: LanguageName,
    /// Initial binding refusals keyed by enabled rule index.
    pub(super) initial_refusals: FxHashMap<Count, FileRefusal>,
    /// Populated project layout tables and partials.
    pub(super) populated: PopulatedLayouts<S::Table>,
    /// Named relation tables read for active groups.
    pub(super) group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    /// Starting finding index recorded before evaluating rules on this file.
    pub(super) first_finding_idx: Count,
    /// Whether multiple prepared groups share this file's language.
    pub(super) load_sharing: LoadSharing,
    /// Whether enabled rules visit each prepared group's bindings in canonical order.
    pub(super) canonical_order: BindingOrder,
}
