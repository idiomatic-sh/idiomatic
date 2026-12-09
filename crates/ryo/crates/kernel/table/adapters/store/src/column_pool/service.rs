//! Build 139's thread-local size-class column pool and worker share guard.

use super::interface::ColumnPool;
use super::types::{CellBudget, PoolColumns, ShareEntry, ShareId, SizeClass};
use crate::tables::constants::{
    CLASSES, COLUMN_LIST_CAP, KEEP, POOL_CELLS, POOL_COLUMN_CAP, ROWS_IN, ROWS_OUT,
    UNKNOWN_ROOM_MAX_CLASS,
};
use crate::tables::types::StorePoint;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::{CellWord, Count, RowCount, WorkerShare};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

/// Thread-local size-class column storage and current cell count.
type PoolState = ([Vec<Vec<CellWord>>; CLASSES], usize);

thread_local! {
    static POOL: RefCell<PoolState> = const { RefCell::new(([const { Vec::new() }; CLASSES], 0)) };
    static POOL_LIMIT: Cell<usize> = const { Cell::new(POOL_CELLS) };
    static POOL_SHARES: RefCell<Vec<ShareEntry>> = const { RefCell::new(Vec::new()) };
    static NEXT_SHARE_ID: Cell<u64> = const { Cell::new(1) };
    static COLS: RefCell<Vec<Vec<Vec<CellWord>>>> = const { RefCell::new(Vec::new()) };
}

/// Build 139's thread-local size-class pool, the one `ColumnPool` the edges pass.
#[derive(Clone, Debug)]
pub struct ColumnPoolService<I> {
    /// Measuring adapter recording pool lifecycle points.
    kit: I,
}

impl<I: Instruments> ColumnPoolService<I> {
    /// Takes the instrumentation kit that measures each pool operation once.
    #[must_use = "discarding the service drops the configured column pool"]
    pub const fn new(kit: I) -> Self {
        Self { kit }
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
    /// Unique identifier of this active share entry on its thread so out-of-order drops restore cleanly.
    share_id: ShareId,
    /// Marker preventing `PoolShare` from crossing threads.
    _not_send: PhantomData<Rc<()>>,
}

impl Drop for PoolShare {
    fn drop(&mut self) {
        let _restored = POOL_SHARES.try_with(|shares| {
            let mut stack = shares.borrow_mut();
            if let Some(pos) = stack.iter().rposition(|entry| entry.id == self.share_id) {
                let _removed = stack.remove(pos);
            }
            let next_limit = stack.last().map_or(POOL_CELLS, |entry| entry.limit.0);
            let _updated = POOL_LIMIT.try_with(|limit| limit.set(next_limit));
        });
    }
}

impl<I: Instruments> ColumnPool for ColumnPoolService<I> {
    type Share = PoolShare;

    fn share(&self, share: WorkerShare) -> Self::Share {
        let workers = usize::from(share.0).max(1);
        let next_limit = POOL_CELLS / workers;
        let start = self.kit.enter(StorePoint::PoolShare.into());
        let share_id = ShareId(NEXT_SHARE_ID.with(|next| {
            let current = next.get();
            next.set(current.wrapping_add(1));
            current
        }));
        POOL_SHARES.with(|shares| {
            shares.borrow_mut().push(ShareEntry {
                id: share_id,
                limit: CellBudget(next_limit),
            });
        });
        POOL_LIMIT.with(|limit| limit.set(next_limit));
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(workers).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: u64::try_from(next_limit).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        PoolShare {
            share_id,
            _not_send: PhantomData,
        }
    }

    fn list(&self, columns: Count) -> PoolColumns {
        let width = usize::from(columns);
        let start = self.kit.enter(StorePoint::PoolList.into());
        let kept = COLS.with(|lists| lists.borrow_mut().pop());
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
                    name: ROWS_IN,
                    value: u64::try_from(width).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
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
        POOL.with(|pool| {
            let mut state = pool.borrow_mut();
            for _ in 0..count {
                target.push(take_column(&mut state, room));
            }
        });
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(requested_rows).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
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
        if !list.is_empty()
            && let Ok(()) = POOL.try_with(|pool| {
                let limit = POOL_LIMIT.try_with(Cell::get).unwrap_or(POOL_CELLS);
                let (buckets, cells) = &mut *pool.borrow_mut();
                for mut column in list.drain(..) {
                    let capacity = column.capacity();
                    if capacity == 0
                        || capacity > POOL_COLUMN_CAP
                        || cells.saturating_add(capacity) > limit
                    {
                        continue;
                    }
                    column.clear();
                    let class = size_class(CellBudget(capacity));
                    if let Some(bucket) = buckets.get_mut(class.0) {
                        *cells += capacity;
                        retained_cells += capacity;
                        bucket.push(column);
                    }
                }
            })
        {}
        give_list(list);
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: ROWS_IN,
                    value: u64::try_from(count).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: ROWS_OUT,
                    value: u64::try_from(retained_cells).unwrap_or(u64::MAX).into(),
                },
            ],
        );
    }
}

/// Computes the size class `floor(log2(capacity))` for a non-zero capacity.
fn size_class(capacity: CellBudget) -> SizeClass {
    let leading = capacity.0.leading_zeros();
    let shift = usize::BITS.saturating_sub(1).saturating_sub(leading);
    SizeClass(usize::try_from(shift).unwrap_or(0).min(CLASSES - 1))
}

/// Pops a fitting pooled column from its size-class range without undersized reallocation.
fn take_column(state: &mut PoolState, room: RowCount) -> Vec<CellWord> {
    let requested = usize::from(room);
    if requested == 0 {
        let end = UNKNOWN_ROOM_MAX_CLASS.min(CLASSES - 1);
        for class in 0..=end {
            if let Some(bucket) = state.0.get_mut(class)
                && let Some(column) = bucket.pop()
            {
                state.1 = state.1.saturating_sub(column.capacity());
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
        && let Some(bucket) = state.0.get_mut(floor_class)
        && bucket
            .last()
            .is_some_and(|column| column.capacity() >= requested)
        && let Some(column) = bucket.pop()
    {
        state.1 = state.1.saturating_sub(column.capacity());
        return column;
    }
    let end = ceil_class.saturating_add(4).min(CLASSES - 1);
    for class in ceil_class..=end {
        if let Some(bucket) = state.0.get_mut(class)
            && let Some(mut column) = bucket.pop()
        {
            state.1 = state.1.saturating_sub(column.capacity());
            if column.capacity() < requested {
                column.reserve_exact(requested);
            }
            return column;
        }
    }
    Vec::with_capacity(requested)
}

/// Returns an emptied outer column list to the thread-local cache when within caps.
fn give_list(list: Vec<Vec<CellWord>>) {
    let capacity = list.capacity();
    if capacity == 0 || capacity > COLUMN_LIST_CAP {
        return;
    }
    if let Ok(()) = COLS.try_with(|lists| {
        let mut lists = lists.borrow_mut();
        if lists.len() < KEEP {
            lists.push(list);
        }
    }) {}
}

/// Returns the current thread's active pool cell limit (for crate-internal tests).
#[cfg(test)]
pub(crate) fn current_limit() -> CellBudget {
    CellBudget(POOL_LIMIT.with(Cell::get))
}

/// Returns the current thread's retained pooled cell count (for crate-internal tests).
#[cfg(test)]
pub(crate) fn current_pooled_cells() -> CellBudget {
    CellBudget(POOL.with(|pool| pool.borrow().1))
}

/// Clears this thread's column pool and list cache (for isolated crate-internal tests).
#[cfg(test)]
pub(crate) fn clear_thread_pool() {
    POOL.with(|pool| {
        let (buckets, cells) = &mut *pool.borrow_mut();
        for bucket in buckets.iter_mut() {
            bucket.clear();
        }
        *cells = 0;
    });
    COLS.with(|lists| lists.borrow_mut().clear());
    POOL_SHARES.with(|shares| shares.borrow_mut().clear());
    POOL_LIMIT.with(|limit| limit.set(POOL_CELLS));
}
