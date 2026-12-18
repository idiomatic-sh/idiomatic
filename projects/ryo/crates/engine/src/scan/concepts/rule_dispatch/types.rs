//! Shared per-file rule dispatch contexts, queued frontiers, and populated project layouts.

use crate::file_visit::types::{FrozenScan, GroupKey, GroupWorkerState};
use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_relations::types::{NamedEntry, NamedReadResult};
use crate::scan::concepts::outcomes::types::QueuedFrontier;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    CarriedBlock, FileAnswers, FileBytes, HostSource, PartialRead, ScanCounters, ScanFile,
};
use crate::screen::types::Verdict;
use rustc_hash::FxHashMap;
use ryo_operators::run::interface::RunServicePort;
use ryo_relations::description::types::LanguageName;
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::{tree_read::types::FileColumns, tree_read::types::Presence};
use std::collections::BTreeMap;

/// Map key scoping one populated project layout to its owning prepared group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupLayoutKey {
    /// Owning prepared `(load, target)` group.
    pub group: GroupKey,
    /// Selected project layout ordinal.
    pub layout: Count,
}

/// Populated project layouts and their partial reads for one file visit, keyed per group.
#[derive(Debug)]
pub struct PopulatedLayouts<T> {
    /// Filled project tables indexed by [`GroupLayoutKey`] in schema order.
    pub tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<T>>>,
    /// Per-[`GroupLayoutKey`] partial reads.
    pub partials: FxHashMap<GroupLayoutKey, Vec<PartialRead>>,
    /// Accumulated `visit_projects` counter across all populated layouts.
    pub visit_projects: Count,
}

/// Shared read-only per-file inputs for evaluating individual enabled rules.
pub struct RuleLoopContext<'a, S>
where
    S: Tables,
{
    /// File request being evaluated.
    pub file: &'a ScanFile<'a>,
    /// File raw bytes.
    pub source_bytes: FileBytes<'a>,
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Producing language name.
    pub language_name: &'a LanguageName,
    /// Initial binding refusals keyed by enabled rule index.
    pub initial_refusals: &'a FxHashMap<Count, FileRefusal>,
    /// Screening verdicts in enabled-rule order.
    pub verdicts: &'a [Verdict],
    /// Populated project layouts for this file.
    pub populated: &'a PopulatedLayouts<S::Table>,
    /// Named relation tables read for active groups.
    pub group_named: &'a BTreeMap<GroupKey, NamedReadResult<S::Table>>,
}

/// Mutable per-file dispatch outputs updated across enabled rule evaluations.
pub struct RuleDispatchState<'a, 's, S, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Immutable shared scan preparation.
    pub(crate) shared: &'s FrozenScan<'s>,
    /// Per-group worker state map.
    pub(crate) groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
    /// Empty fallback tree for files without a language lend.
    pub(crate) empty_tree: &'a FileColumns,
    /// Lightweight store handle.
    pub(crate) reader_store: &'a S,
    /// Per-group host tables populated at worker open.
    pub(crate) group_host_tables:
        &'a BTreeMap<GroupKey, BTreeMap<HostSource, Result<S::Table, FileRefusal>>>,
    /// Empty fallback host map when a group has no host tables.
    pub(crate) empty_hosts: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Staged carry batches keyed by group.
    pub(crate) group_batches: &'a mut BTreeMap<GroupKey, CarryBatch<S::Table>>,
    /// Monotonic block counter across all carry batches for this file.
    pub(crate) next_block: &'a mut CarriedBlock,
    /// Frontiers queued during rule evaluation for flushing after carry.
    pub(crate) queued_frontiers: &'a mut Vec<QueuedFrontier>,
    /// Destination per-file rule answers.
    pub(crate) findings: &'a mut FileAnswers<S::Answers>,
    /// Language classification of the visited file.
    pub(crate) counters: &'a mut ScanCounters,
}
