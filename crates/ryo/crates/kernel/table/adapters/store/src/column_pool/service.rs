//! Per-thread size-class column pool and worker share guard.

use super::interface::ColumnPool;
use super::types::{
    CellBudget, PoolColumns, PoolColumnsStorage, PoolRegistry, ShareEntry, ShareId, SizeClass,
    ThreadPool,
};
use crate::tables::constants::{
    CLASSES, COLUMN_LIST_CAP, KEEP, POOL_CELLS, POOL_COLUMN_CAP, UNKNOWN_ROOM_MAX_CLASS,
};
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_table::{CellWord, Count, RowCount, WorkerShare};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{MutexGuard, PoisonError};
use std::thread::ThreadId;

impl PoolColumns {
    /// Reserves only outer capacity for `width` columns.
    #[must_use = "discarding the allocated batch loses its reserved outer capacity"]
    pub fn with_capacity(width: Count) -> Self {
        Self::from(PoolColumnsStorage {
            columns: Vec::with_capacity(usize::from(width)),
        })
    }

    /// Takes cleared donor buffers from the end, reserving `room` and allocating missing buffers.
    pub fn take_from(&mut self, donor: &mut Self, room: RowCount, width: Count) {
        let wanted = usize::from(width);
        let rows = usize::from(room);
        let target = &mut self.as_mut().columns;
        let source = &mut donor.as_mut().columns;
        target.reserve(wanted);
        for _ in 0..wanted {
            let mut buffer = source.pop().unwrap_or_default();
            buffer.clear();
            if buffer.capacity() < rows {
                buffer.reserve_exact(rows);
            }
            target.push(buffer);
        }
    }

    /// Wraps an internal column vector list for transfer across the pool contract.
    pub(crate) fn from_vec(columns: Vec<Vec<CellWord>>) -> Self {
        Self::from(PoolColumnsStorage { columns })
    }

    /// Extracts the underlying column vectors inside the store crate.
    pub(crate) fn into_vec(self) -> Vec<Vec<CellWord>> {
        PoolColumnsStorage::from(self).columns
    }

    /// Borrows the underlying column vectors mutably inside the store crate.
    pub(crate) fn as_mut_vec(&mut self) -> &mut Vec<Vec<CellWord>> {
        &mut self.as_mut().columns
    }
}

/// Build 139's per-thread size-class pool, the one `ColumnPool` the edges pass.
#[derive(Clone, Debug)]
pub struct ColumnPoolService<I> {
    /// Measuring adapter recording pool lifecycle points.
    kit: I,
    /// Shared per-thread column pool storage keyed by `ThreadId`.
    registry: PoolRegistry,
}

impl<I: Instruments> ColumnPoolService<I> {
    /// Takes the instrumentation kit that measures each pool operation once.
    #[must_use = "discarding the service drops the configured column pool"]
    pub fn new(kit: I) -> Self {
        Self {
            kit,
            registry: PoolRegistry::default(),
        }
    }

    /// Returns the current thread's active pool cell limit (for crate-internal tests).
    #[cfg(test)]
    pub(crate) fn current_limit(&self) -> CellBudget {
        let map = lock_registry(&self.registry);
        map.get(&std::thread::current().id())
            .map_or(CellBudget(POOL_CELLS), |slot| slot.limit)
    }

    /// Returns the current thread's retained pooled cell count (for crate-internal tests).
    #[cfg(test)]
    pub(crate) fn current_pooled_cells(&self) -> CellBudget {
        let map = lock_registry(&self.registry);
        map.get(&std::thread::current().id())
            .map_or(CellBudget(0), |slot| slot.cells)
    }

    /// Clears this thread's column pool and list cache (for isolated crate-internal tests).
    #[cfg(test)]
    pub(crate) fn clear_thread_pool(&self) {
        let mut map = lock_registry(&self.registry);
        let _removed = map.remove(&std::thread::current().id());
    }
}

/// Restores the creating thread's previous pool share when dropped.
///
/// `PoolShare` is bound to the thread that opened it and cannot be sent across threads:
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_store::ColumnPoolService;
/// use ryo_store::column_pool::interface::ColumnPool;
/// use ryo_table::{Count, WorkerShare};
///
/// let pool = ColumnPoolService::new(Off);
/// let share = pool.share(WorkerShare(Count::from(2)));
/// std::thread::scope(|scope| {
///     scope.spawn(move || {
///         let _guard = share;
///     });
/// });
/// ```
#[derive(Debug)]
pub struct PoolShare {
    /// Shared pool registry holding this thread's share stack.
    registry: PoolRegistry,
    /// Thread whose share stack this guard updates on drop.
    thread_id: ThreadId,
    /// Unique identifier of this active share entry on its thread so out-of-order drops restore cleanly.
    share_id: ShareId,
    /// Marker preventing `PoolShare` from crossing threads.
    _not_send: PhantomData<Rc<()>>,
}

impl Drop for PoolShare {
    fn drop(&mut self) {
        let mut map = lock_registry(&self.registry);
        if let Some(slot) = map.get_mut(&self.thread_id) {
            if let Some(pos) = slot
                .shares
                .iter()
                .rposition(|entry| entry.id == self.share_id)
            {
                let _removed = slot.shares.remove(pos);
            }
            slot.limit = slot
                .shares
                .last()
                .map_or(CellBudget(POOL_CELLS), |entry| entry.limit);
        }
    }
}

impl<I: Instruments> ColumnPool for ColumnPoolService<I> {
    type Share = PoolShare;

    fn share(&self, share: WorkerShare) -> Self::Share {
        let workers = usize::from(share.0).max(1);
        let next_limit = POOL_CELLS / workers;
        let start = self.kit.enter(StorePoint::PoolShare.into());
        let thread_id = std::thread::current().id();
        let share_id = {
            let mut map = lock_registry(&self.registry);
            let slot = map.entry(thread_id).or_default();
            let current = slot.next_share_id;
            slot.next_share_id = ShareId(current.0.wrapping_add(1));
            slot.shares.push(ShareEntry {
                id: current,
                limit: CellBudget(next_limit),
            });
            slot.limit = CellBudget(next_limit);
            current
        };
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: u64::try_from(workers).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
                    value: u64::try_from(next_limit).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        PoolShare {
            registry: self.registry.clone(),
            thread_id,
            share_id,
            _not_send: PhantomData,
        }
    }

    fn list(&self, columns: Count) -> PoolColumns {
        let width = usize::from(columns);
        let start = self.kit.enter(StorePoint::PoolList.into());
        let kept = {
            let mut map = lock_registry(&self.registry);
            map.get_mut(&std::thread::current().id())
                .and_then(|slot| slot.lists.pop())
        };
        let mut list = match kept {
            Some(mut list) => {
                list.reserve(width);
                list
            }
            None => Vec::with_capacity(width),
        };
        list.clear();
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: u64::try_from(width).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
                    value: u64::try_from(list.capacity()).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        PoolColumns::from_vec(list)
    }

    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        let requested_rows = usize::from(room);
        let count = usize::from(columns);
        let start = self.kit.enter(StorePoint::PoolTake.into());
        let target = into.as_mut_vec();
        target.reserve(count);
        {
            let mut map = lock_registry(&self.registry);
            let slot = map.entry(std::thread::current().id()).or_default();
            for _ in 0..count {
                target.push(take_column(slot, room));
            }
        }
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: u64::try_from(requested_rows).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
    }

    fn give(&self, columns: PoolColumns) {
        let mut list = columns.into_vec();
        let count = list.len();
        let start = self.kit.enter(StorePoint::PoolGive.into());
        let mut retained_cells = 0_usize;
        {
            let mut map = lock_registry(&self.registry);
            let slot = map.entry(std::thread::current().id()).or_default();
            let limit = slot.limit.0;
            for mut column in list.drain(..) {
                let capacity = column.capacity();
                if capacity == 0
                    || capacity > POOL_COLUMN_CAP
                    || slot.cells.0.saturating_add(capacity) > limit
                {
                    continue;
                }
                column.clear();
                let class = size_class(CellBudget(capacity));
                if let Some(bucket) = slot.buckets.get_mut(class.0) {
                    slot.cells = CellBudget(slot.cells.0 + capacity);
                    retained_cells += capacity;
                    bucket.push(column);
                }
            }
            give_list(slot, list);
        }
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
                    value: u64::try_from(retained_cells).unwrap_or(u64::MAX).into(),
                },
            ],
        );
    }
}

/// Locks the per-thread pool map, recovering cleanly if a prior worker panicked.
fn lock_registry(registry: &PoolRegistry) -> MutexGuard<'_, FxHashMap<ThreadId, ThreadPool>> {
    registry.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Computes the size class `floor(log2(capacity))` for a non-zero capacity.
fn size_class(capacity: CellBudget) -> SizeClass {
    let leading = capacity.0.leading_zeros();
    let shift = usize::BITS.saturating_sub(1).saturating_sub(leading);
    SizeClass(usize::try_from(shift).unwrap_or(0).min(CLASSES - 1))
}

/// Pops a fitting pooled column from its size-class range without undersized reallocation.
fn take_column(slot: &mut ThreadPool, room: RowCount) -> Vec<CellWord> {
    let requested = usize::from(room);
    if requested == 0 {
        let end = UNKNOWN_ROOM_MAX_CLASS.min(CLASSES - 1);
        for class in 0..=end {
            if let Some(bucket) = slot.buckets.get_mut(class)
                && let Some(column) = bucket.pop()
            {
                slot.cells = CellBudget(slot.cells.0.saturating_sub(column.capacity()));
                return column;
            }
        }
        return Vec::new();
    }
    let floor_class = size_class(CellBudget(requested)).0;
    let ceil_bits = usize::BITS.saturating_sub((requested - 1).leading_zeros());
    let ceil_class = usize::try_from(ceil_bits)
        .unwrap_or(CLASSES - 1)
        .min(CLASSES - 1);
    if floor_class < ceil_class
        && let Some(bucket) = slot.buckets.get_mut(floor_class)
        && bucket
            .last()
            .is_some_and(|column| column.capacity() >= requested)
        && let Some(column) = bucket.pop()
    {
        slot.cells = CellBudget(slot.cells.0.saturating_sub(column.capacity()));
        return column;
    }
    let end = ceil_class.saturating_add(4).min(CLASSES - 1);
    for class in ceil_class..=end {
        if let Some(bucket) = slot.buckets.get_mut(class)
            && let Some(mut column) = bucket.pop()
        {
            slot.cells = CellBudget(slot.cells.0.saturating_sub(column.capacity()));
            if column.capacity() < requested {
                column.reserve_exact(requested);
            }
            return column;
        }
    }
    Vec::with_capacity(requested)
}

/// Returns an emptied outer column list to this thread's cache when within caps.
fn give_list(slot: &mut ThreadPool, list: Vec<Vec<CellWord>>) {
    let capacity = list.capacity();
    if capacity == 0 || capacity > COLUMN_LIST_CAP {
        return;
    }
    if slot.lists.len() < KEEP {
        slot.lists.push(list);
    }
}
