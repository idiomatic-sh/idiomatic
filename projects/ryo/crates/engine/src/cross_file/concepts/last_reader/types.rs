//! Last-reader bookkeeping types (`WorkScope`, `ReaderItem`, `ReaderUsage`, `ReaderTracker`).

use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use std::sync::atomic::{AtomicBool, AtomicUsize};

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
pub(crate) struct WorkScope {
    /// Canonical binding ordinal.
    pub binding: BindingPlace,
    /// Interned inventory path list ordinal.
    pub inventory: Count,
    /// Interned admitted path list ordinal.
    pub files: Count,
}

/// Input work descriptor consumed by [`super::service::LastReaderService::count_readers`].
pub(crate) struct ReaderItem<'a> {
    /// Canonical binding place for this rule.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Ordered project inventory paths.
    pub inventory: &'a [FilePath],
    /// Ordered admitted file paths.
    pub files: &'a [FilePath],
    /// File IDs whose frontiers this work item reads (empty when uncut).
    pub frontier_files: &'a [FileId],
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

/// Thread-safe reference counts across all requests in a call so carried tables release
/// immediately inside shard execution after their final reader finishes.
#[derive(Debug, Default)]
pub(crate) struct ReaderTracker {
    /// Scope assigned to each work item index.
    pub scopes: Vec<WorkScope>,
    /// Distinct work items sharing each [`WorkScope`].
    pub scope_repeats: FxHashMap<WorkScope, Count>,
    /// Remaining atomic reader count for each frontier slot.
    pub frontier_refs: FxHashMap<FrontierSlotKey, AtomicUsize>,
    /// Remaining atomic reader count for each packed carried block.
    pub block_refs: FxHashMap<BlockKey, AtomicUsize>,
    /// Count of carried blocks whose remaining reader count is still above zero.
    pub live_blocks: AtomicUsize,
    /// Per-work-item list of frontier slots and blocks to decrement on completion.
    pub usage: Vec<ReaderUsage>,
}
