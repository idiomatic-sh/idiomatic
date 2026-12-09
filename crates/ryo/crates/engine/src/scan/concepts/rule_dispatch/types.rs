//! Shared per-file rule dispatch contexts, queued frontiers, and populated project layouts.

use crate::scan::concepts::crossing_origins::service::CarryBatch;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::concepts::file_relations::types::NamedReadResult;
use crate::scan::concepts::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup,
};
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, PartialRead, ScanCounters,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingLayout, FileBytes, RequestPlace, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashMap;
use ryo_operators::HostedNumber;
use ryo_plan::BindingNumber;
use ryo_relations::{LanguageName, RelationName};
use ryo_table::{Count, Tables};
use ryo_tree::{FileTree, Presence};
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
    /// Filled project tables indexed by [`GroupLayoutKey`] then relation name string.
    pub tables: BTreeMap<GroupLayoutKey, BTreeMap<String, T>>,
    /// Per-[`GroupLayoutKey`] partial reads.
    pub partials: FxHashMap<GroupLayoutKey, Vec<PartialRead>>,
    /// Accumulated `visit_projects` counter across all populated layouts.
    pub visit_projects: Count,
}

/// Disjointly borrowed prepared group, worker state, layout, and binding number for one rule.
pub(crate) struct ResolvedRuleGroup<'a, 's, S>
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
    pub worker_group: &'a mut GroupWorkerState<S>,
    /// Dense per-group binding ordinal.
    pub binding_num: BindingNumber,
}

/// Shared read-only per-file inputs for evaluating individual enabled rules.
pub(crate) struct RuleLoopContext<'a, S, P>
where
    S: Tables,
{
    /// File request being evaluated.
    pub file: &'a ScanFile<'a, P>,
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
    /// Empty fallback table map.
    pub empty_map: &'a BTreeMap<String, S::Table>,
    /// Empty fallback error map.
    pub empty_err_map: &'a FxHashMap<RelationName, FileRefusal>,
}

/// Mutable per-file dispatch outputs updated across enabled rule evaluations.
pub(crate) struct RuleDispatchState<'a, 's, S, H>
where
    S: Tables,
{
    /// Immutable shared scan preparation.
    pub shared: &'s FrozenScan<'s, H>,
    /// Per-group worker state map.
    pub groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S>>,
    /// Empty fallback tree for files without a language lend.
    pub empty_tree: &'a FileTree,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Host tables populated at worker open.
    pub host_by_number: &'a FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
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
