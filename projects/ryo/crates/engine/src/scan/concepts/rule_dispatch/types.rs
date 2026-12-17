//! Shared per-file rule dispatch contexts, queued frontiers, and populated project layouts.

use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, NamedEntry, NamedReadResult};
use crate::scan::concepts::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::BindingPlace;
use crate::scan::types::FileAnswers;
use crate::scan::types::PartialRead;
use crate::scan::types::ScanCounters;
use crate::scan::types::{
    BindingLayout, EnabledRule, FileBytes, HostSource, RequestPlace, ScanFile,
};
use crate::scan::types::{CarriedBlock, CarriedInput};
use crate::screen::types::Verdict;
use rustc_hash::FxHashMap;
use ryo_language::author::types::SourcePath;
use ryo_operators::run::interface::RunServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::description::types::LanguageName;
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::{tree_read::types::FileColumns, tree_read::types::Presence};
use std::collections::BTreeMap;

/// Pending frontier queued during evaluation and emitted immediately after `Carry`.
pub(crate) struct QueuedFrontier {
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Owning prepared group, used to scope carry failures to only the failed group.
    pub group: Option<GroupKey>,
    /// Stored frontier status.
    pub kind: QueuedFrontierKind,
}

/// Owned payload of a queued frontier.
pub(crate) enum QueuedFrontierKind {
    /// Carried crossing inputs plus partial reads.
    Rows {
        /// Crossing inputs in cut order.
        inputs: Vec<CarriedInput>,
        /// Dependent partial reads.
        partial: Vec<PartialRead>,
    },
    /// Proved empty with partial reads.
    Empty {
        /// Dependent partial reads.
        partial: Vec<PartialRead>,
    },
    /// Syntax rejected.
    SyntaxRejected,
    /// Rule refused.
    Refused(FileRefusal),
}

/// Map key scoping one populated project layout to its owning prepared group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GroupLayoutKey {
    /// Owning prepared `(load, target)` group.
    pub group: GroupKey,
    /// Selected project layout ordinal.
    pub layout: Count,
}

/// Populated project layouts and their partial reads for one file visit, keyed per group.
pub(crate) struct PopulatedLayouts<T> {
    /// Filled project tables indexed by [`GroupLayoutKey`] in schema order.
    pub tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<T>>>,
    /// Per-[`GroupLayoutKey`] partial reads.
    pub partials: FxHashMap<GroupLayoutKey, Vec<PartialRead>>,
    /// Accumulated `visit_projects` counter across all populated layouts.
    pub visit_projects: Count,
}

/// Disjointly borrowed prepared group, worker state, layout, and binding number for one rule.
pub(crate) struct ResolvedRuleGroup<'a, 's, S, Exec: RunServicePort<S>>
where
    S: Tables,
{
    /// Owning group key.
    pub key: GroupKey,
    /// Selected project layout for this binding.
    pub layout: BindingLayout,
    /// Immutable prepared group.
    pub group: &'s PreparedGroup,
    /// Mutable per-worker group state.
    pub worker_group: &'a mut GroupWorkerState<S, Exec>,
    /// Dense per-group binding ordinal.
    pub binding_num: BindingNumber,
}

/// Shared read-only per-file inputs for evaluating individual enabled rules.
pub(crate) struct RuleLoopContext<'a, S>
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
    /// Named relation reads keyed by prepared group.
    pub group_named: &'a BTreeMap<GroupKey, NamedReadResult<S::Table>>,
}

/// Bundled immutable rule identity and context passed to fast-path and body dispatch helpers.
pub(crate) struct RuleTarget<'a, S>
where
    S: Tables,
{
    /// Owning group key.
    pub key: GroupKey,
    /// Selected project layout.
    pub layout: BindingLayout,
    /// Prepared immutable group.
    pub group: &'a PreparedGroup,
    /// Dense binding ordinal in `group`.
    pub binding_num: BindingNumber,
    /// Enabled rule metadata.
    pub enabled: &'a EnabledRule,
    /// Screening verdict for this rule.
    pub verdict: Verdict,
    /// Whether this binding is a split cut rule.
    pub is_cut: Presence,
    /// Per-file loop context.
    pub loop_ctx: &'a RuleLoopContext<'a, S>,
    /// Active or empty syntax tree.
    pub tree_ref: &'a FileColumns,
    /// Run-wide paths slice.
    pub paths: &'a [SourcePath<'a>],
    /// Static catalog snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Worker reader store handle.
    pub reader_store: &'a S,
    /// Worker-resident hosted tables for the owning group.
    pub host_tables: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Host sources declared for the active binding.
    pub binding_hosted: &'a [HostSource],
}

/// Mutable per-rule outputs split-borrowed from [`RuleDispatchState`].
pub(crate) struct RuleOutputs<'a, S>
where
    S: Tables,
{
    /// Staged carry batches keyed by group.
    pub group_batches: &'a mut BTreeMap<GroupKey, CarryBatch<S>>,
    /// Monotonic block counter.
    pub next_block: &'a mut CarriedBlock,
    /// Pending frontiers vector.
    pub queued_frontiers: &'a mut Vec<QueuedFrontier>,
    /// Per-file counters.
    pub counters: &'a mut ScanCounters,
}

/// Mutable per-file dispatch outputs updated across enabled rule evaluations.
pub(crate) struct RuleDispatchState<'a, 's, S, H, Exec: RunServicePort<S>>
where
    S: Tables,
{
    /// Immutable shared scan preparation.
    pub shared: &'s FrozenScan<'s, H>,
    /// Per-group worker state map.
    pub groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
    /// Empty fallback tree for files without a language lend.
    pub empty_tree: &'a FileColumns,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Per-group host tables populated at worker open.
    pub group_host_tables:
        &'a BTreeMap<GroupKey, BTreeMap<HostSource, Result<S::Table, FileRefusal>>>,
    /// Empty fallback host map when a group has no host tables.
    pub empty_hosts: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Staged carry batches keyed by group.
    pub group_batches: &'a mut BTreeMap<GroupKey, CarryBatch<S>>,
    /// Monotonic block counter across all carry batches for this file.
    pub next_block: &'a mut CarriedBlock,
    /// Frontiers queued during rule evaluation for flushing after carry.
    pub queued_frontiers: &'a mut Vec<QueuedFrontier>,
    /// Destination per-file rule answers.
    pub findings: &'a mut FileAnswers<S>,
    /// Per-file scan counters.
    pub counters: &'a mut ScanCounters,
}
