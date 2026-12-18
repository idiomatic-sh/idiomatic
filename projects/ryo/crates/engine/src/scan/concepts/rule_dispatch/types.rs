//! Shared per-file rule dispatch contexts, queued frontiers, and populated project layouts.

use crate::file_visit::types::{FrozenScan, GroupKey, GroupWorkerState, PreparedGroup};
use crate::scan::concepts::crossing_origins::types::CarryBatch;
use crate::scan::concepts::file_relations::types::{NamedEntry, NamedReadResult};
use crate::scan::concepts::outcomes::types::QueuedFrontier;
use crate::scan::concepts::rule_eval::types::{LentFileLoan, NodeEvalContext};
use crate::scan::errors::FileRefusal;
use crate::scan::types::CarriedBlock;
use crate::scan::types::EnabledRule;
use crate::scan::types::FileAnswers;
use crate::scan::types::FileBytes;
use crate::scan::types::HostSource;
use crate::scan::types::PartialRead;
use crate::scan::types::ScanCounters;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;
use core::marker::PhantomData;
use rustc_hash::FxHashMap;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort;
use ryo_plan::lower::types::BindingNumber;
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

/// Disjointly borrowed prepared group, worker state, layout, and binding number for one rule.
pub(crate) struct ResolvedRuleGroup<'a, 's, S, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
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
    /// Named relation reads keyed by prepared group.
    pub group_named: &'a BTreeMap<GroupKey, NamedReadResult<S::Table>>,
}

/// Mutable per-rule outputs split-borrowed from [`RuleDispatchState`].
pub(crate) struct RuleOutputs<'a, S>
where
    S: Tables,
{
    /// Staged carry batches keyed by group.
    pub group_batches: &'a mut BTreeMap<GroupKey, CarryBatch<S::Table>>,
    /// Monotonic block counter.
    pub next_block: &'a mut CarriedBlock,
    /// Pending frontiers vector.
    pub queued_frontiers: &'a mut Vec<QueuedFrontier>,
    /// Per-file counters.
    pub counters: &'a mut ScanCounters,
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

/// Worker buffers and read-only file inputs borrowed for one turn of the dispatch loop.
pub(super) struct RuleTurnState<'a, 'data, 'f, 'state, 'scan, S, F, Loc, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// File inputs and screening verdicts.
    pub(super) loop_ctx: &'a RuleLoopContext<'data, S>,
    /// Provider loan for lazy fills and syntax rendering.
    pub(super) lent: &'a mut LentFileLoan<'f, F>,
    /// Exclusive loan of worker buffers and publication destinations.
    pub(super) state: &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
    /// Span locator for this file.
    pub(super) locate: &'a mut Loc,
}

/// Resolved group and target metadata ready for fast-path screening or full evaluation.
pub(super) struct ResolvedRuleState<'a, 'data, 'f, 'r, S, F, Loc, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Owning group key.
    pub(super) key: GroupKey,
    /// Selected project layout.
    pub(super) layout: BindingLayout,
    /// Prepared immutable group.
    pub(super) group: &'a PreparedGroup,
    /// Dense binding ordinal in `group`.
    pub(super) binding_num: BindingNumber,
    /// Enabled rule metadata.
    pub(super) enabled: &'r EnabledRule,
    /// Screening verdict for this rule.
    pub(super) verdict: Verdict,
    /// Whether this binding is a split cut rule.
    pub(super) is_cut: Presence,
    /// Frozen shared scan preparation.
    pub(super) shared: &'a FrozenScan<'a>,
    /// Per-file loop context.
    pub(super) loop_ctx: &'a RuleLoopContext<'data, S>,
    /// Active or empty syntax tree.
    pub(super) tree_ref: &'a FileColumns,
    /// Worker reader store handle.
    pub(super) reader_store: &'a S,
    /// Worker-resident hosted tables for the owning group.
    pub(super) host_tables: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Provider loan for lazy reads.
    pub(super) lent: &'a mut LentFileLoan<'f, F>,
    /// Worker buffers and screen scratch.
    pub(super) worker_group: &'a mut GroupWorkerState<S, Exec>,
    /// Span locator bound to the file.
    pub(super) locate: &'a mut Loc,
    /// Publication destinations.
    pub(super) outputs: RuleOutputs<'a, S>,
    /// Per-file answer collector.
    pub(super) findings: &'a mut FileAnswers<S::Answers>,
}

/// Active rule state prepared with immutable [`NodeEvalContext`] and merged [`PreparedProgram`].
pub(super) struct ActiveRuleState<'a, 'data, 'f, 'r, S, F, Loc, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Owning group key.
    pub(super) key: GroupKey,
    /// Prepared immutable group.
    pub(super) group: &'a PreparedGroup,
    /// Dense binding ordinal in `group`.
    pub(super) binding_num: BindingNumber,
    /// Enabled rule metadata.
    pub(super) enabled: &'r EnabledRule,
    /// Screening verdict for this rule.
    pub(super) verdict: Verdict,
    /// Whether this binding is a split cut rule.
    pub(super) is_cut: Presence,
    /// Mutable group worker buffers and screen scratch.
    pub(super) worker_group: &'a mut GroupWorkerState<S, Exec>,
    /// Provider loan for lazy fills and syntax rendering.
    pub(super) lent: &'a mut LentFileLoan<'f, F>,
    /// Span locator bound to the open file.
    pub(super) locate: &'a mut Loc,
    /// Mutable carry and frontier outputs.
    pub(super) outputs: RuleOutputs<'a, S>,
    /// Destination per-file answers.
    pub(super) findings: &'a mut FileAnswers<S::Answers>,
    /// Immutable file view shared across recursive demands.
    pub(super) eval_ctx: NodeEvalContext<'a, S, S::Table>,
    /// Merged plan of this binding.
    pub(super) plan: &'a PreparedProgram,
    /// Accumulated partial reads for this rule evaluation.
    pub(super) partials: Vec<PartialRead>,
    /// Lifetime marker pinning `'data` loop borrows.
    pub(super) loop_marker: PhantomData<&'data ()>,
}
