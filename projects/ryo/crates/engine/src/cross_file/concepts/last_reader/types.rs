//! Last-reader bookkeeping types (`WorkScope`, `ReaderItem`, `ReaderUsage`, `ReaderTracker`).

use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey};
use crate::cross_file::types::OwnedCutFrontier;
use crate::scan::types::BindingPlace;

use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, RwLock};

/// Whether more than one work item shares a [`WorkScope`] and may reuse evaluations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepeatEligibility {
    /// Only one work item uses this scope.
    Single,
    /// Two or more work items share this scope.
    Repeated,
}

/// Repeat-eligibility scope key identifying `(binding, inventory_list, admitted_files_list)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkScope {
    /// Canonical binding ordinal.
    pub(crate) binding: BindingPlace,
    /// Interned inventory path list ordinal.
    pub(crate) inventory: Count,
    /// Interned admitted path list ordinal.
    pub(crate) files: Count,
}

/// Input work descriptor consumed by [`super::service::LastReaderService::count_readers`].
#[derive(Debug)]
pub struct ReaderItem<'a> {
    /// Canonical binding place for this rule.
    pub(crate) binding: BindingPlace,
    /// Request ordinal.
    pub(crate) request: RequestPlace,
    /// Ordered project inventory paths.
    pub(crate) inventory: &'a [FilePath],
    /// Ordered admitted file paths.
    pub(crate) files: &'a [FilePath],
    /// File IDs whose frontiers this work item reads (empty when uncut).
    pub(crate) frontier_files: &'a [FileId],
}

/// Frontier slots and carried blocks read by one cross-file work item.
#[derive(Debug, Default)]
pub(crate) struct ReaderUsage {
    /// Whether this work item's reader counts have already been released.
    pub released: AtomicBool,
    /// Frontier slots consulted by this work item.
    pub frontiers: Vec<FrontierSlotKey>,
    /// Packed carried blocks referenced by those frontiers.
    pub blocks: Vec<BlockKey>,
}

/// Retained cut frontier or carried block slot borrowed from [`HandoverRetentionServicePort`].
#[derive(Debug)]
pub enum RetainedSlot<T> {
    /// Handle is still live and retained until its final reader releases it.
    Live(RetainedHandle<T>),
    /// Handle has already been released by its final reader or `release_all`.
    Released,
}

/// Shared reference handle keeping a retained frontier or carried block alive during use.
#[derive(Debug)]
pub struct RetainedHandle<T>(pub(super) Arc<T>);

/// Thread-safe reference counts across all requests in a call so carried tables release
/// immediately inside shard execution after their final reader finishes.
#[derive(Debug, Default)]
pub struct ReaderTracker {
    /// Scope assigned to each work item index.
    pub(crate) scopes: Vec<WorkScope>,
    /// Distinct work items sharing each [`WorkScope`].
    pub(crate) scope_repeats: FxHashMap<WorkScope, Count>,
    /// Remaining atomic reader count for each frontier slot.
    pub(crate) frontier_refs: FxHashMap<FrontierSlotKey, AtomicUsize>,
    /// Remaining atomic reader count for each packed carried block.
    pub(crate) block_refs: FxHashMap<BlockKey, AtomicUsize>,
    /// Count of carried blocks whose remaining reader count is still above zero.
    pub(crate) live_blocks: AtomicUsize,
    /// Per-work-item list of frontier slots and blocks to decrement on completion.
    pub(crate) usage: Vec<ReaderUsage>,
}

/// Active retention state stored inside `LastReaderService` while shards run.
pub(super) struct LastReaderRetentionState<S: Tables> {
    /// Per-work-item atomic reader counters.
    pub(super) tracker: ReaderTracker,
    /// Retained packed blocks released concurrently as final readers finish.
    pub(super) blocks: RwLock<FxHashMap<BlockKey, Arc<S::Packed>>>,
    /// Retained cut frontiers released concurrently as final readers finish.
    pub(super) frontiers: RwLock<FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>>,
}
