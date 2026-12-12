//! Per-thread size-class column pool and worker share guard.

use super::interface::ColumnPool;
use super::types::{
    ActiveShares, CellBudget, PoolColumns, PoolRegistry, ShareEntry, ShareId, SizeClass,
    ThreadPool, ThreadSlot,
};
use crate::tables::constants::{
    CLASSES, COLUMN_LIST_CAP, KEEP, MIN_KEEP_LISTS, POOL_CELLS, POOL_COLUMN_CAP,
    UNKNOWN_ROOM_MAX_CLASS,
};
use crate::tables::types::{StoreCount, StorePoint};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_table::{CellWord, Count, RowCount, WorkerShare};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLockReadGuard, RwLockWriteGuard};
use std::thread::ThreadId;

impl PoolColumns {
    /// Reserves only outer capacity for `width` columns.
    #[must_use = "discarding the allocated batch loses its reserved outer capacity"]
    pub fn with_capacity(width: Count) -> Self {
        Self {
            columns: Vec::with_capacity(usize::from(width)),
        }
    }

    /// Takes cleared donor buffers from the end, reserving `room` and allocating missing buffers.
    pub fn take_from(&mut self, donor: &mut Self, room: RowCount, width: Count) {
        let wanted = usize::from(width);
        let rows = usize::from(room);
        let target = &mut self.columns;
        let source = &mut donor.columns;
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
        Self { columns }
    }

    /// Extracts the underlying column vectors inside the store crate.
    pub(crate) fn into_vec(self) -> Vec<Vec<CellWord>> {
        self.columns
    }

    /// Borrows the underlying column vectors mutably inside the store crate.
    pub(crate) fn as_mut_vec(&mut self) -> &mut Vec<Vec<CellWord>> {
        &mut self.columns
    }
}

/// Build 139's per-thread size-class pool, the one `ColumnPool` the edges pass.
#[derive(Clone, Debug)]
pub struct ColumnPoolService<I> {
    /// Measuring adapter recording pool lifecycle points.
    kit: I,
    /// Shared per-thread column pool storage keyed by `ThreadId`.
    registry: PoolRegistry,
    /// Direct handle to a worker thread's pool slot when bound via `for_share`,
    /// eliminating global `RwLock` registry lookups on every `list`/`take`/`give`.
    bound_slot: Option<Arc<Mutex<ThreadSlot>>>,
}

impl<I: Instruments> ColumnPoolService<I> {
    /// Takes the instrumentation kit that measures each pool operation once.
    #[must_use = "discarding the service drops the configured column pool"]
    pub fn new(kit: I) -> Self {
        Self {
            kit,
            registry: PoolRegistry::default(),
            bound_slot: None,
        }
    }

    /// Returns the current thread's active pool cell limit (for crate-internal tests).
    #[cfg(test)]
    pub(crate) fn current_limit(&self) -> CellBudget {
        get_slot(&self.registry, std::thread::current().id())
            .map_or(CellBudget(POOL_CELLS), |slot| lock_slot(&slot).pool.limit)
    }

    /// Returns the current thread's retained pooled cell count (for crate-internal tests).
    #[cfg(test)]
    pub(crate) fn current_pooled_cells(&self) -> CellBudget {
        get_slot(&self.registry, std::thread::current().id())
            .map_or(CellBudget(0), |slot| lock_slot(&slot).pool.cells)
    }

    /// Returns the current thread's accounted live retained-table cell count (for crate-internal tests).
    #[cfg(test)]
    pub(crate) fn current_retained_cells(&self) -> CellBudget {
        get_slot(&self.registry, std::thread::current().id())
            .map_or(CellBudget(0), |slot| lock_slot(&slot).pool.retained_cells)
    }

    /// Clears this thread's column pool and list cache (for isolated crate-internal tests).
    #[cfg(test)]
    pub(crate) fn clear_thread_pool(&self) {
        let mut drained_buckets = None;
        let mut drained_lists = Vec::new();
        if let Some(slot) = get_slot(&self.registry, std::thread::current().id()) {
            let mut guard = lock_slot(&slot);
            drained_buckets = Some(core::mem::replace(
                &mut guard.pool.buckets,
                [const { Vec::new() }; CLASSES],
            ));
            drained_lists = core::mem::take(&mut guard.pool.lists);
            guard.pool.cells = CellBudget(0);
            guard.pool.retained_cells = CellBudget(0);
        }
        drop(drained_buckets);
        drop(drained_lists);
    }

    /// Returns the number of thread entries currently retained in the pool registry (for tests).
    #[cfg(test)]
    pub(crate) fn tracked_threads(&self) -> Count {
        Count::from(read_registry(&self.registry).len())
    }

    /// Credits `released_retained` cells back to this thread's pool budget and returns `columns`.
    fn give_inner(&self, released_retained: Count, columns: PoolColumns) {
        let released = usize::from(released_retained);
        let list = columns.into_vec();
        if list.is_empty() && released == 0 {
            return;
        }
        let count = list.len();
        let start = self.kit.enter(StorePoint::PoolGive.into());
        let mut retained_cells = CellBudget(0_usize);
        let dropped_list = if let Some(slot) = &self.bound_slot {
            let mut guard = lock_slot(slot);
            guard.pool.retained_cells =
                CellBudget(guard.pool.retained_cells.0.saturating_sub(released));
            if guard.active_shares.0 == 0 || list.is_empty() {
                Some(list)
            } else {
                give_into_pool(&mut guard.pool, list, &mut retained_cells)
            }
        } else if let Some(slot) = get_slot(&self.registry, std::thread::current().id()) {
            let mut guard = lock_slot(&slot);
            guard.pool.retained_cells =
                CellBudget(guard.pool.retained_cells.0.saturating_sub(released));
            if guard.active_shares.0 == 0 || list.is_empty() {
                Some(list)
            } else {
                give_into_pool(&mut guard.pool, list, &mut retained_cells)
            }
        } else {
            Some(list)
        };
        drop(dropped_list);
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: StoreCount::RowsIn.into(),
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: StoreCount::RowsOut.into(),
                    value: u64::try_from(retained_cells.0).unwrap_or(u64::MAX).into(),
                },
            ],
        );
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
    /// Shared pool registry holding per-thread slots.
    registry: PoolRegistry,
    /// Direct handle to this thread's pool slot.
    slot: Arc<Mutex<ThreadSlot>>,
    /// Thread whose slot this guard updates on drop.
    thread_id: ThreadId,
    /// Unique identifier of this active share entry on its thread so out-of-order drops restore cleanly.
    share_id: ShareId,
    /// Marker preventing `PoolShare` from crossing threads.
    _not_send: PhantomData<Rc<()>>,
}

impl Drop for PoolShare {
    fn drop(&mut self) {
        let mut drained_buckets: Option<[Vec<Vec<CellWord>>; CLASSES]> = None;
        let mut drained_lists: Vec<Vec<Vec<CellWord>>> = Vec::new();
        let mut evicted: Vec<Vec<CellWord>> = Vec::new();
        let should_remove = {
            let mut guard = lock_slot(&self.slot);
            if let Some(pos) = guard
                .pool
                .shares
                .iter()
                .rposition(|entry| entry.id == self.share_id)
            {
                let _removed = guard.pool.shares.remove(pos);
            }
            guard.active_shares = ActiveShares(guard.active_shares.0.saturating_sub(1));
            guard.pool.limit = guard
                .pool
                .shares
                .last()
                .map_or(CellBudget(POOL_CELLS), |entry| entry.limit);
            guard.pool.max_lists = guard
                .pool
                .shares
                .last()
                .map_or(Count::from(KEEP), |entry| entry.max_lists);
            if guard.active_shares.0 == 0 {
                drained_buckets = Some(core::mem::replace(
                    &mut guard.pool.buckets,
                    [const { Vec::new() }; CLASSES],
                ));
                drained_lists = core::mem::take(&mut guard.pool.lists);
                guard.pool.cells = CellBudget(0);
                guard.pool.retained_cells = CellBudget(0);
                true
            } else {
                evict_excess_pooled(&mut guard.pool, &mut evicted);
                let max_lists = usize::from(guard.pool.max_lists);
                if guard.pool.lists.len() > max_lists {
                    drained_lists.extend(guard.pool.lists.drain(max_lists..));
                }
                false
            }
        };
        drop(drained_buckets);
        drop(drained_lists);
        drop(evicted);
        if should_remove {
            let mut map = write_registry(&self.registry);
            let still_empty = map
                .get(&self.thread_id)
                .is_some_and(|entry| lock_slot(entry).active_shares.0 == 0);
            if still_empty {
                let _removed = map.remove(&self.thread_id);
            }
        }
    }
}

impl<I: Instruments> ColumnPool for ColumnPoolService<I> {
    type Share = PoolShare;

    fn share(&self, share: WorkerShare) -> Self::Share {
        let workers = usize::from(share.0).max(1);
        let next_limit = POOL_CELLS / workers;
        let next_lists = Count::from((KEEP / workers).max(MIN_KEEP_LISTS));
        let start = self.kit.enter(StorePoint::PoolShare.into());
        let thread_id = std::thread::current().id();
        let slot = get_or_insert_slot(&self.registry, thread_id);
        let mut drained_lists: Vec<Vec<Vec<CellWord>>> = Vec::new();
        let share_id = {
            let mut guard = lock_slot(&slot);
            guard.active_shares = ActiveShares(guard.active_shares.0.saturating_add(1));
            let current = guard.pool.next_share_id;
            guard.pool.next_share_id = ShareId(current.0.wrapping_add(1));
            guard.pool.shares.push(ShareEntry {
                id: current,
                limit: CellBudget(next_limit),
                max_lists: next_lists,
            });
            guard.pool.limit = CellBudget(next_limit);
            guard.pool.max_lists = next_lists;
            let max_lists = usize::from(next_lists);
            if guard.pool.lists.len() > max_lists {
                drained_lists.extend(guard.pool.lists.drain(max_lists..));
            }
            current
        };
        drop(drained_lists);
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
            slot,
            thread_id,
            share_id,
            _not_send: PhantomData,
        }
    }

    fn for_share(&self, share: &Self::Share) -> Self {
        Self {
            kit: self.kit.clone(),
            registry: self.registry.clone(),
            bound_slot: Some(Arc::clone(&share.slot)),
        }
    }

    fn list(&self, columns: Count) -> PoolColumns {
        let width = usize::from(columns);
        let start = self.kit.enter(StorePoint::PoolList.into());
        let kept = if let Some(slot) = &self.bound_slot {
            lock_slot(slot).pool.lists.pop()
        } else {
            get_slot(&self.registry, std::thread::current().id())
                .and_then(|slot| lock_slot(&slot).pool.lists.pop())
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
        let start_len = target.len();
        if count > 0 {
            if let Some(slot) = &self.bound_slot {
                let mut guard = lock_slot(slot);
                for _ in 0..count {
                    match pop_pooled_column(&mut guard.pool, room) {
                        Some(column) => target.push(column),
                        None => break,
                    }
                }
            } else if let Some(slot) = get_slot(&self.registry, std::thread::current().id()) {
                let mut guard = lock_slot(&slot);
                for _ in 0..count {
                    match pop_pooled_column(&mut guard.pool, room) {
                        Some(column) => target.push(column),
                        None => break,
                    }
                }
            } else {
                // No pooled slot exists for this thread yet; fall through to allocate requested columns.
            }
        }
        if requested_rows > 0
            && let Some(added) = target.get_mut(start_len..)
        {
            for column in added {
                if column.capacity() < requested_rows {
                    column.reserve_exact(requested_rows);
                }
            }
        }
        let wanted_len = start_len.saturating_add(count);
        while target.len() < wanted_len {
            target.push(if requested_rows == 0 {
                Vec::new()
            } else {
                Vec::with_capacity(requested_rows)
            });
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

    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count {
        let requested_rows = usize::from(room);
        let count = usize::from(columns);
        let start = self.kit.enter(StorePoint::PoolTake.into());
        let target = into.as_mut_vec();
        target.reserve(count);
        let mut capacity_sum = 0_usize;
        for _ in 0..count {
            let column = if requested_rows == 0 {
                Vec::new()
            } else {
                Vec::with_capacity(requested_rows)
            };
            capacity_sum = capacity_sum.saturating_add(column.capacity());
            target.push(column);
        }
        let charged = self.recharge_retained(Count::from(0), Count::from(capacity_sum));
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
        charged
    }

    fn recharge_retained(&self, previous: Count, next: Count) -> Count {
        let prev = usize::from(previous);
        let target = usize::from(next);
        let mut evicted: Vec<Vec<CellWord>> = Vec::new();
        let charged = if let Some(slot) = &self.bound_slot {
            let mut guard = lock_slot(slot);
            guard.pool.retained_cells = CellBudget(
                guard
                    .pool
                    .retained_cells
                    .0
                    .saturating_sub(prev)
                    .saturating_add(target),
            );
            evict_excess_pooled(&mut guard.pool, &mut evicted);
            next
        } else if let Some(slot) = get_slot(&self.registry, std::thread::current().id()) {
            let mut guard = lock_slot(&slot);
            guard.pool.retained_cells = CellBudget(
                guard
                    .pool
                    .retained_cells
                    .0
                    .saturating_sub(prev)
                    .saturating_add(target),
            );
            evict_excess_pooled(&mut guard.pool, &mut evicted);
            next
        } else {
            Count::from(0)
        };
        drop(evicted);
        charged
    }

    fn give(&self, columns: PoolColumns) {
        self.give_inner(Count::from(0), columns);
    }

    fn give_retained(&self, retained_cells: Count, columns: PoolColumns) {
        self.give_inner(retained_cells, columns);
    }
}

/// Acquires a shared read lock on the per-thread pool registry, recovering cleanly from poison.
fn read_registry(
    registry: &PoolRegistry,
) -> RwLockReadGuard<'_, FxHashMap<ThreadId, Arc<Mutex<ThreadSlot>>>> {
    registry.0.read().unwrap_or_else(PoisonError::into_inner)
}

/// Acquires an exclusive write lock on the per-thread pool registry, recovering cleanly from poison.
fn write_registry(
    registry: &PoolRegistry,
) -> RwLockWriteGuard<'_, FxHashMap<ThreadId, Arc<Mutex<ThreadSlot>>>> {
    registry.0.write().unwrap_or_else(PoisonError::into_inner)
}

/// Locks one thread's pool slot, recovering cleanly if a prior worker panicked.
fn lock_slot(slot: &Mutex<ThreadSlot>) -> MutexGuard<'_, ThreadSlot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks up `thread_id`'s slot under a shared read lock without inserting.
fn get_slot(registry: &PoolRegistry, thread_id: ThreadId) -> Option<Arc<Mutex<ThreadSlot>>> {
    read_registry(registry).get(&thread_id).cloned()
}

/// Returns `thread_id`'s slot via the read-lock fast path, taking the write lock only for new threads.
fn get_or_insert_slot(registry: &PoolRegistry, thread_id: ThreadId) -> Arc<Mutex<ThreadSlot>> {
    if let Some(existing) = get_slot(registry, thread_id) {
        return existing;
    }
    let mut map = write_registry(registry);
    Arc::clone(
        map.entry(thread_id)
            .or_insert_with(|| Arc::new(Mutex::new(ThreadSlot::default()))),
    )
}

/// Computes the size class `floor(log2(capacity))` for a non-zero capacity.
fn size_class(capacity: CellBudget) -> SizeClass {
    let leading = capacity.0.leading_zeros();
    let shift = usize::BITS.saturating_sub(1).saturating_sub(leading);
    SizeClass(usize::try_from(shift).unwrap_or(0).min(CLASSES - 1))
}

/// Pops a fitting pooled column from its size-class range without allocating under the lock.
fn pop_pooled_column(pool: &mut ThreadPool, room: RowCount) -> Option<Vec<CellWord>> {
    let requested = usize::from(room);
    if requested == 0 {
        let end = UNKNOWN_ROOM_MAX_CLASS.min(CLASSES - 1);
        for class in 0..=end {
            if let Some(bucket) = pool.buckets.get_mut(class)
                && let Some(column) = bucket.pop()
            {
                pool.cells = CellBudget(pool.cells.0.saturating_sub(column.capacity()));
                return Some(column);
            }
        }
        return None;
    }
    let floor_class = size_class(CellBudget(requested)).0;
    let ceil_bits = usize::BITS.saturating_sub((requested - 1).leading_zeros());
    let ceil_class = usize::try_from(ceil_bits)
        .unwrap_or(CLASSES - 1)
        .min(CLASSES - 1);
    if floor_class < ceil_class
        && let Some(bucket) = pool.buckets.get_mut(floor_class)
        && bucket
            .last()
            .is_some_and(|column| column.capacity() >= requested)
        && let Some(column) = bucket.pop()
    {
        pool.cells = CellBudget(pool.cells.0.saturating_sub(column.capacity()));
        return Some(column);
    }
    let end = ceil_class.saturating_add(1).min(CLASSES - 1);
    for class in ceil_class..=end {
        if let Some(bucket) = pool.buckets.get_mut(class)
            && let Some(column) = bucket.pop()
        {
            pool.cells = CellBudget(pool.cells.0.saturating_sub(column.capacity()));
            return Some(column);
        }
    }
    None
}

/// Returns an emptied outer column list to this thread's cache, or returns it to drop outside the lock.
fn give_list(pool: &mut ThreadPool, list: Vec<Vec<CellWord>>) -> Option<Vec<Vec<CellWord>>> {
    let capacity = list.capacity();
    if capacity == 0
        || capacity > COLUMN_LIST_CAP
        || pool.lists.len() >= usize::from(pool.max_lists)
    {
        return Some(list);
    }
    pool.lists.push(list);
    None
}

/// Evicts idle pooled columns (largest classes first) into `evicted` so
/// `pool.cells + pool.retained_cells <= pool.limit`. Callers drop `evicted` outside the lock.
fn evict_excess_pooled(pool: &mut ThreadPool, evicted: &mut Vec<Vec<CellWord>>) {
    let max_idle = pool.limit.0.saturating_sub(pool.retained_cells.0);
    if pool.cells.0 <= max_idle {
        return;
    }
    for bucket in pool.buckets.iter_mut().rev() {
        while pool.cells.0 > max_idle {
            let Some(column) = bucket.pop() else {
                break;
            };
            pool.cells = CellBudget(pool.cells.0.saturating_sub(column.capacity()));
            evicted.push(column);
        }
        if pool.cells.0 <= max_idle {
            break;
        }
    }
}

/// Returns a column batch into `pool` up to its active cell limit minus live retained cells,
/// returning any rejected buffers to drop outside the lock.
fn give_into_pool(
    pool: &mut ThreadPool,
    mut list: Vec<Vec<CellWord>>,
    retained_cells: &mut CellBudget,
) -> Option<Vec<Vec<CellWord>>> {
    let max_idle = pool.limit.0.saturating_sub(pool.retained_cells.0);
    let mut any_rejected = false;
    for entry in &mut list {
        let capacity = entry.capacity();
        if capacity == 0 {
            continue;
        }
        if capacity > POOL_COLUMN_CAP || pool.cells.0.saturating_add(capacity) > max_idle {
            any_rejected = true;
            continue;
        }
        let class = size_class(CellBudget(capacity));
        if let Some(bucket) = pool.buckets.get_mut(class.0) {
            let mut column = core::mem::take(entry);
            column.clear();
            pool.cells = CellBudget(pool.cells.0 + capacity);
            *retained_cells = CellBudget(retained_cells.0 + capacity);
            bucket.push(column);
        } else {
            any_rejected = true;
        }
    }
    if any_rejected {
        Some(list)
    } else {
        list.clear();
        give_list(pool, list)
    }
}
