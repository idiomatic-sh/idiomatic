//! Last-reader reference counting and release of carried blocks and frontiers inside `cross_file`.
use super::interface::{HandoverRetentionServicePort, LastReaderServicePort};
use super::types::{
    LastReaderRetentionState, ReaderItem, ReaderTracker, ReaderUsage, RepeatEligibility,
    RetainedHandle, RetainedSlot, WorkScope,
};
use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey, JoinedHandovers};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFilePoint, OwnedCutFrontier};
use crate::scan::types::CarriedInput;
use core::ops::Deref;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::hash::Hash;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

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
pub(super) struct LastReaderService<I, State = ()> {
    /// Measuring adapter for `cross_file.last_reader.*` points.
    instruments: I,
    /// Idle `()` on root service, or concurrent retention state on an active session.
    state: State,
}

impl<I> LastReaderService<I>
where
    I: Instruments,
{
    /// Constructs a last-reader tracking service instrumented with `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            state: (),
        }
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

impl<'a, Policy, S>
    From<(
        &'a Policy,
        ReaderTracker,
        FxHashMap<BlockKey, Arc<S::Packed>>,
        FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
    )> for LastReaderService<&'a Policy, LastReaderRetentionState<S>>
where
    S: Tables,
{
    fn from(
        (owner, tracker, blocks, frontiers): (
            &'a Policy,
            ReaderTracker,
            FxHashMap<BlockKey, Arc<S::Packed>>,
            FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
        ),
    ) -> Self {
        Self {
            instruments: owner,
            state: LastReaderRetentionState {
                tracker,
                blocks: RwLock::new(blocks),
                frontiers: RwLock::new(frontiers),
            },
        }
    }
}

impl<I> LastReaderServicePort for LastReaderService<I>
where
    I: Instruments,
{
    type Retention<'a, S>
        = LastReaderService<&'a Self, LastReaderRetentionState<S>>
    where
        Self: 'a,
        S: Tables + 'a;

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
                let slot_key = FrontierSlotKey {
                    file,
                    binding: item.binding,
                    request: item.request,
                };
                let Some(frontier) = joined.frontiers.get(&slot_key) else {
                    continue;
                };
                usage.frontiers.push(slot_key);
                let _is_new_frontier = bump_atomic(&mut tracker.frontier_refs, slot_key);
                let OwnedCutFrontier::Rows { inputs, .. } = frontier.as_ref() else {
                    continue;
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
                        if bump_atomic(&mut tracker.block_refs, block_key) == CounterInsertion::New
                        {
                            let next = (*tracker.live_blocks.get_mut()).saturating_add(1_usize);
                            *tracker.live_blocks.get_mut() = next;
                        }
                    }
                }
            }
            tracker.usage.push(usage);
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
}

impl<I, S> HandoverRetentionServicePort<S>
    for LastReaderService<&LastReaderService<I>, LastReaderRetentionState<S>>
where
    I: Instruments,
    S: Tables,
{
    fn frontier(&self, key: FrontierSlotKey) -> RetainedSlot<OwnedCutFrontier> {
        let guard = self
            .state
            .frontiers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.get(&key).map_or(RetainedSlot::Released, |entry| {
            RetainedSlot::Live(RetainedHandle(Arc::clone(entry)))
        })
    }

    fn block(&self, key: BlockKey) -> RetainedSlot<S::Packed> {
        let guard = self
            .state
            .blocks
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.get(&key).map_or(RetainedSlot::Released, |entry| {
            RetainedSlot::Live(RetainedHandle(Arc::clone(entry)))
        })
    }

    fn release_after_reader(&self, work_index: Count) {
        let Some(usage) = self.state.tracker.usage.get(usize::from(work_index)) else {
            return;
        };
        if usage.released.swap(true, Ordering::AcqRel) {
            return;
        }
        let start = self
            .instruments
            .instruments
            .enter(CrossFilePoint::LastReaderRelease.into());
        let mut dead_frontiers = Vec::new();
        for &slot_key in &usage.frontiers {
            if let Some(counter) = self.state.tracker.frontier_refs.get(&slot_key)
                && counter.fetch_sub(1_usize, Ordering::AcqRel) == 1_usize
            {
                dead_frontiers.push(slot_key);
            }
        }
        if !dead_frontiers.is_empty() {
            let mut guard = self
                .state
                .frontiers
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for key in dead_frontiers {
                let _removed = guard.remove(&key);
            }
        }
        let mut dead_blocks = Vec::new();
        for &block_key in &usage.blocks {
            if let Some(counter) = self.state.tracker.block_refs.get(&block_key)
                && counter.fetch_sub(1_usize, Ordering::AcqRel) == 1_usize
            {
                let _prev = self
                    .state
                    .tracker
                    .live_blocks
                    .fetch_sub(1_usize, Ordering::AcqRel);
                dead_blocks.push(block_key);
            }
        }
        if !dead_blocks.is_empty() {
            let mut guard = self
                .state
                .blocks
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for key in dead_blocks {
                let _removed = guard.remove(&key);
            }
        }
        self.instruments.instruments.leave(start, &[]);
    }

    fn release_all(&self) {
        for work_index in 0_usize..self.state.tracker.usage.len() {
            self.release_after_reader(Count::from(work_index));
        }
        self.state
            .frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.state
            .blocks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl<T> Clone for RetainedHandle<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Deref for RetainedHandle<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> AsRef<T> for RetainedHandle<T> {
    fn as_ref(&self) -> &T {
        self.0.as_ref()
    }
}
