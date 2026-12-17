//! Last-reader reference counting and release of carried blocks and frontiers inside `cross_file`.
use super::interface::LastReaderServicePort;
use super::types::{ReaderItem, ReaderTracker, ReaderUsage, RepeatEligibility, WorkScope};
use crate::cross_file::concepts::joined::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::CrossFilePoint;
use crate::scan::concepts::crossing_origins::types::CarriedInput;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::hash::Hash;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};

impl From<(&ReaderTracker, WorkScope)> for RepeatEligibility {
    fn from((tracker, scope): (&ReaderTracker, WorkScope)) -> Self {
        if tracker
            .scope_repeats
            .get(&scope)
            .is_some_and(|&count| usize::from(count) > 1_usize)
        {
            Self::Repeated
        } else {
            Self::Single
        }
    }
}
impl ReaderTracker {
    /// Returns the number of carried blocks still alive (not yet released).
    #[cfg(test)]
    pub(crate) fn live_block_count(&self) -> Count {
        Count::from(self.live_blocks.load(Ordering::Acquire))
    }
}

/// Sub-service owning instrumentation for last-reader reference counting and table release.
#[derive(Clone, Debug)]
pub(super) struct LastReaderService<I> {
    /// Measuring adapter for `cross_file.last_reader.*` points.
    instruments: I,
}

impl<I> LastReaderService<I>
where
    I: Instruments,
{
    /// Constructs a last-reader tracking service instrumented with `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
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
    K: Eq + Hash,
{
    let entry = map.entry(key).or_insert_with(|| Count::from(0_usize));
    *entry = Count::from(usize::from(*entry).saturating_add(1_usize));
}

/// Whether incrementing a reader counter created a new entry or bumped an existing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CounterInsertion {
    /// First reader observed for this key.
    New,
    /// Additional reader observed for an existing key.
    Existing,
}

/// Increments an atomic reader counter in `map` by one, reporting whether `key` was newly added.
fn bump_atomic<K>(map: &mut FxHashMap<K, AtomicUsize>, key: K) -> CounterInsertion
where
    K: Eq + Hash,
{
    if let Some(counter) = map.get_mut(&key) {
        let next = (*counter.get_mut()).saturating_add(1_usize);
        *counter.get_mut() = next;
        CounterInsertion::Existing
    } else {
        let _prev = map.insert(key, AtomicUsize::new(1_usize));
        CounterInsertion::New
    }
}

/// Records frontier slot and carried block references for one file of a work item.
fn record_file_frontier<P>(
    file: FileId,
    item: &ReaderItem<'_>,
    frontiers: &FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
    blocks: &FxHashMap<BlockKey, Arc<P>>,
    tracker: &mut ReaderTracker,
    usage: &mut ReaderUsage,
) {
    let slot_key = FrontierSlotKey {
        file,
        binding: item.binding,
        request: item.request,
    };
    let Some(frontier) = frontiers.get(&slot_key) else {
        return;
    };
    usage.frontiers.push(slot_key);
    let _is_new_frontier = bump_atomic(&mut tracker.frontier_refs, slot_key);
    let OwnedCutFrontier::Rows { inputs, .. } = frontier.as_ref() else {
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
        if blocks.contains_key(&block_key) {
            usage.blocks.push(block_key);
            if bump_atomic(&mut tracker.block_refs, block_key) == CounterInsertion::New {
                let next = (*tracker.live_blocks.get_mut()).saturating_add(1_usize);
                *tracker.live_blocks.get_mut() = next;
            }
        }
    }
}

impl<I> LastReaderServicePort for LastReaderService<I>
where
    I: Instruments,
{
    fn count_readers<S>(
        &self,
        items: &[ReaderItem<'_>],
        joined: &JoinedHandovers<S>,
    ) -> ReaderTracker
    where
        S: Tables,
    {
        let start = self
            .instruments
            .enter(CrossFilePoint::LastReaderCount.into());
        let mut path_lists: FxHashMap<&[FilePath], Count> = FxHashMap::default();
        let mut next_list_id = Count::from(0_usize);

        let mut tracker = ReaderTracker::default();
        tracker.scopes.reserve(items.len());
        tracker.usage.reserve(items.len());

        {
            let frontiers_guard = joined
                .frontiers
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            let blocks_guard = joined.blocks.read().unwrap_or_else(PoisonError::into_inner);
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
                    record_file_frontier(
                        file,
                        item,
                        &frontiers_guard,
                        &blocks_guard,
                        &mut tracker,
                        &mut usage,
                    );
                }
                tracker.usage.push(usage);
            }
        }

        let block_count = u64::try_from(tracker.block_refs.len()).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(block_count),
            }],
        );
        tracker
    }
    fn release_after_reader<S>(
        &self,
        tracker: &ReaderTracker,
        work_index: Count,
        joined: &JoinedHandovers<S>,
    ) where
        S: Tables,
    {
        let Some(usage) = tracker.usage.get(usize::from(work_index)) else {
            return;
        };
        if usage.released.swap(true, Ordering::AcqRel) {
            return;
        }
        let start = self
            .instruments
            .enter(CrossFilePoint::LastReaderRelease.into());
        let mut dead_frontiers = Vec::new();
        for &slot_key in &usage.frontiers {
            if let Some(counter) = tracker.frontier_refs.get(&slot_key)
                && counter.fetch_sub(1_usize, Ordering::AcqRel) == 1_usize
            {
                dead_frontiers.push(slot_key);
            }
        }
        joined.release_frontiers_batch(&dead_frontiers);
        let mut dead_blocks = Vec::new();
        for &block_key in &usage.blocks {
            if let Some(counter) = tracker.block_refs.get(&block_key)
                && counter.fetch_sub(1_usize, Ordering::AcqRel) == 1_usize
            {
                let _prev = tracker.live_blocks.fetch_sub(1_usize, Ordering::AcqRel);
                dead_blocks.push(block_key);
            }
        }
        joined.release_blocks_batch(&dead_blocks);
        self.instruments.leave(start, &[]);
    }
    fn release_all<S>(&self, tracker: &ReaderTracker, joined: &JoinedHandovers<S>)
    where
        S: Tables,
    {
        for work_index in 0_usize..tracker.usage.len() {
            self.release_after_reader(tracker, Count::from(work_index), joined);
        }
        joined.clear_unvisited();
    }
}

impl<S: Tables> JoinedHandovers<S> {
    /// Releases a batch of frontier slots under a single write lock.
    fn release_frontiers_batch(&self, keys: &[FrontierSlotKey]) {
        if keys.is_empty() {
            return;
        }
        let mut guard = self
            .frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        for &key in keys {
            let _removed = guard.remove(&key);
        }
    }

    /// Releases a batch of carried blocks under a single write lock.
    fn release_blocks_batch(&self, keys: &[BlockKey]) {
        if keys.is_empty() {
            return;
        }
        let mut guard = self.blocks.write().unwrap_or_else(PoisonError::into_inner);
        for &key in keys {
            let _removed = guard.remove(&key);
        }
    }

    /// Drops any remaining unvisited carried blocks and frontiers during final cleanup.
    fn clear_unvisited(&self) {
        self.frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.blocks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}
