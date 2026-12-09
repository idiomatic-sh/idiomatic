//! Last-reader reference counting and release of carried blocks and frontiers inside `cross_file`.

use super::types::{ReaderTracker, ReaderUsage, WorkScope};
use crate::cross_file::concepts::joined::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::cross_file::constants::{
    CROSS_FILE_LAST_READER_COUNT, CROSS_FILE_LAST_READER_RELEASE, ROWS_OUT,
};
use crate::scan::concepts::crossing_origins::types::CarriedInput;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_relations::FileId;
use ryo_table::{Count, Tables};

/// Input work descriptor consumed by [`count_readers`].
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

/// Interns a borrowed path slice into a dense list ordinal.
fn intern_path_list<'a>(
    path_lists: &mut FxHashMap<&'a [FilePath], Count>,
    next_list_id: &mut Count,
    slice: &'a [FilePath],
) -> Count {
    if let Some(&id) = path_lists.get(slice) {
        return id;
    }
    let id = *next_list_id;
    *next_list_id = Count::from(usize::from(id).saturating_add(1_usize));
    let _prev = path_lists.insert(slice, id);
    id
}

/// Increments a [`Count`] entry in a map by one.
fn bump_count<K>(map: &mut FxHashMap<K, Count>, key: K)
where
    K: Eq + std::hash::Hash,
{
    let entry = map.entry(key).or_insert_with(|| Count::from(0_usize));
    *entry = Count::from(usize::from(*entry).saturating_add(1_usize));
}

/// Records frontier slot and carried block references for one file of a work item.
fn record_file_frontier<S>(
    file: FileId,
    item: &ReaderItem<'_>,
    joined: &JoinedHandovers<S>,
    tracker: &mut ReaderTracker,
    usage: &mut ReaderUsage,
) where
    S: Tables,
{
    let slot_key = FrontierSlotKey {
        file,
        binding: item.binding,
        request: item.request,
    };
    let Some(frontier) = joined.frontiers.get(&slot_key) else {
        return;
    };
    usage.frontiers.push(slot_key);
    bump_count(&mut tracker.frontier_refs, slot_key);
    let OwnedCutFrontier::Rows { inputs, .. } = frontier else {
        return;
    };
    for &carried in inputs {
        let CarriedInput::Block(block_id) = carried else {
            continue;
        };
        let block_key = BlockKey {
            file,
            block: block_id,
        };
        if joined.blocks.contains_key(&block_key) {
            usage.blocks.push(block_key);
            bump_count(&mut tracker.block_refs, block_key);
        }
    }
}

/// Counts readers per frontier slot and per carried block across all work items of the call.
pub(crate) fn count_readers<S, I>(
    items: &[ReaderItem<'_>],
    joined: &JoinedHandovers<S>,
    instruments: &I,
) -> ReaderTracker
where
    S: Tables,
    I: Instruments,
{
    let start = instruments.enter(CROSS_FILE_LAST_READER_COUNT);
    let mut path_lists: FxHashMap<&[FilePath], Count> = FxHashMap::default();
    let mut next_list_id = Count::from(0_usize);

    let mut tracker = ReaderTracker::default();
    tracker.scopes.reserve(items.len());
    tracker.usage.reserve(items.len());

    for item in items {
        let inv_id = intern_path_list(&mut path_lists, &mut next_list_id, item.inventory);
        let files_id = intern_path_list(&mut path_lists, &mut next_list_id, item.files);
        let scope = WorkScope {
            binding: item.binding,
            inventory: inv_id,
            files: files_id,
        };
        tracker.scopes.push(scope);
        bump_count(&mut tracker.scope_repeats, scope);

        let mut usage = ReaderUsage::default();
        for &file in item.frontier_files {
            record_file_frontier(file, item, joined, &mut tracker, &mut usage);
        }
        tracker.usage.push(usage);
    }

    let block_count = u64::try_from(tracker.block_refs.len()).unwrap_or(u64::MAX);
    instruments.leave(
        start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(block_count),
        }],
    );
    tracker
}

/// Decrements reader counts for `work_index` and releases every frontier and carried block whose
/// count reaches zero.
pub(crate) fn release_after_reader<S, I>(
    tracker: &mut ReaderTracker,
    work_index: Count,
    joined: &mut JoinedHandovers<S>,
    instruments: &I,
) where
    S: Tables,
    I: Instruments,
{
    let start = instruments.enter(CROSS_FILE_LAST_READER_RELEASE);
    if let Some(usage) = tracker.usage.get_mut(usize::from(work_index)) {
        for slot_key in usage.frontiers.drain(..) {
            if let Some(count) = tracker.frontier_refs.get_mut(&slot_key) {
                let remaining = usize::from(*count).saturating_sub(1_usize);
                *count = Count::from(remaining);
                if remaining == 0_usize {
                    let _removed = tracker.frontier_refs.remove(&slot_key);
                    joined.release_frontier(slot_key);
                }
            }
        }
        for block_key in usage.blocks.drain(..) {
            if let Some(count) = tracker.block_refs.get_mut(&block_key) {
                let remaining = usize::from(*count).saturating_sub(1_usize);
                *count = Count::from(remaining);
                if remaining == 0_usize {
                    let _removed = tracker.block_refs.remove(&block_key);
                    joined.release_block(block_key);
                }
            }
        }
    }
    instruments.leave(start, &[]);
}

/// Releases every remaining frontier and carried block once parallel shards finish.
pub(crate) fn release_all<S, I>(
    tracker: &mut ReaderTracker,
    joined: &mut JoinedHandovers<S>,
    instruments: &I,
) where
    S: Tables,
    I: Instruments,
{
    for work_index in 0_usize..tracker.usage.len() {
        release_after_reader(tracker, Count::from(work_index), joined, instruments);
    }
}
