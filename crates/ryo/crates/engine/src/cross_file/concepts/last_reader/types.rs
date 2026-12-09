//! Last-reader bookkeeping types (`WorkScope`, `ReaderUsage`, `ReaderTracker`).

use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey};
use crate::scan::concepts::outcomes::types::BindingPlace;
use rustc_hash::FxHashMap;
use ryo_table::Count;
#[cfg(test)]
use std::sync::atomic::Ordering;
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

impl ReaderTracker {
    /// Reports whether more than one distinct work item shares `scope`.
    #[must_use = "Consult may_repeat before inserting or probing repeat memos."]
    pub(crate) fn may_repeat(&self, scope: WorkScope) -> RepeatEligibility {
        if self
            .scope_repeats
            .get(&scope)
            .is_some_and(|&count| usize::from(count) > 1_usize)
        {
            RepeatEligibility::Repeated
        } else {
            RepeatEligibility::Single
        }
    }

    /// Returns the number of carried blocks still alive (not yet released).
    #[cfg(test)]
    pub(crate) fn live_block_count(&self) -> Count {
        Count::from(self.live_blocks.load(Ordering::Acquire))
    }
}
