//! Opaque column batches and per-thread pool storage types.

use super::constants;
use crate::column_pool::constants::{CLASSES, KEEP, POOL_CELLS};
use instrumentation::{CountName, PointName};
use rustc_hash::FxHashMap;
use ryo_table::table::types::{CellWord, Count};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, Mutex, RwLock};
use std::thread::ThreadId;

/// A thread's pooled cell capacity budget or count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CellBudget(pub usize);

/// Index into the per-thread power-of-two size-class buckets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SizeClass(pub usize);

/// Unique identifier for one active `PoolShare` on its thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShareId(pub u64);

/// One active `PoolShare` entry recorded on its thread so out-of-order drops restore cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShareEntry {
    /// Identifier of the active share guard.
    pub id: ShareId,
    /// Pool cell limit installed by this share guard.
    pub limit: CellBudget,
    /// Outer column-list cache limit installed by this share guard.
    pub max_lists: Count,
}

/// Per-thread column buckets, share stack, and cached outer column lists.
#[derive(Debug)]
pub(crate) struct ThreadPool {
    /// Power-of-two size-class column buckets.
    pub buckets: [Vec<Vec<CellWord>>; CLASSES],
    /// Total pooled cell capacity retained across `buckets`.
    pub cells: CellBudget,
    /// Total cell capacity currently checked out by live retained writers and tables.
    pub retained_cells: CellBudget,
    /// Active pooled cell capacity limit for this thread.
    pub limit: CellBudget,
    /// Active outer column-list cache limit for this thread.
    pub max_lists: Count,
    /// Stack of active `PoolShare` guards for this thread.
    pub shares: Vec<ShareEntry>,
    /// Next monotonic `ShareId` assigned on this thread.
    pub next_share_id: ShareId,
    /// Cached outer column-list vectors for this thread.
    pub lists: Vec<Vec<Vec<CellWord>>>,
}

impl Default for ThreadPool {
    fn default() -> Self {
        Self {
            buckets: [const { Vec::new() }; CLASSES],
            cells: CellBudget(0),
            retained_cells: CellBudget(0),
            limit: CellBudget(POOL_CELLS),
            max_lists: Count::from(KEEP),
            shares: Vec::new(),
            next_share_id: ShareId(1),
            lists: Vec::new(),
        }
    }
}

/// Count of live `PoolShare` guards currently referencing a thread's pool slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActiveShares(pub usize);

/// Per-thread pool slot pairing its column buckets with its live `PoolShare` count.
#[derive(Debug, Default)]
pub(crate) struct ThreadSlot {
    /// Per-thread column buckets, share stack, and cached outer column lists.
    pub pool: ThreadPool,
    /// Number of active `PoolShare` guards currently bound to this thread slot.
    pub active_shares: ActiveShares,
}

/// Shared lock-protected handle to one thread's pool slot.
#[derive(Debug, Default)]
pub(crate) struct SharedSlot(pub Arc<Mutex<ThreadSlot>>);

impl Clone for SharedSlot {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// Shared map of per-thread column pool slots owned by one `ColumnPoolService` instance.
#[derive(Debug, Default)]
pub(crate) struct PoolRegistry(pub Arc<RwLock<FxHashMap<ThreadId, SharedSlot>>>);

impl Clone for PoolRegistry {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// Restores the creating thread's previous pool share when dropped.
///
/// `PoolShare` is bound to the thread that opened it and cannot be sent across threads:
///
/// ```compile_fail,E0277
/// use instrumentation::Off;
/// use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// use ryo_table::table::types::Count;
/// use ryo_table::tables::types::WorkerShare;
///
/// let pool = ryo_column_pool::factory::new(Off);
/// let share = pool.share(WorkerShare(Count::from(2)));
/// std::thread::scope(|scope| {
///     scope.spawn(move || {
///         let _guard = share;
///     });
/// });
/// ```
#[derive(Debug)]
pub(crate) struct PoolShare {
    /// Shared pool registry holding per-thread slots.
    pub registry: PoolRegistry,
    /// Direct handle to this thread's pool slot.
    pub slot: SharedSlot,
    /// Thread whose slot this guard updates on drop.
    pub thread_id: ThreadId,
    /// Unique identifier of this active share entry on its thread so out-of-order drops restore cleanly.
    pub share_id: ShareId,
    /// Marker preventing `PoolShare` from crossing threads.
    pub _not_send: PhantomData<Rc<()>>,
}

/// The store's measuring points; each converts to its stable `store.<area>.<name>` identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoolPoint {
    /// `store.pool.take`.
    Take,
    /// `store.pool.share`.
    Share,
    /// `store.pool.list`.
    List,
    /// `store.pool.give`.
    Give,
}

impl From<PoolPoint> for PointName {
    fn from(point: PoolPoint) -> Self {
        match point {
            PoolPoint::Take => const { instrumentation::point_literal(constants::POINT_POOL_TAKE) },
            PoolPoint::Share => {
                const { instrumentation::point_literal(constants::POINT_POOL_SHARE) }
            }
            PoolPoint::List => const { instrumentation::point_literal(constants::POINT_POOL_LIST) },
            PoolPoint::Give => const { instrumentation::point_literal(constants::POINT_POOL_GIVE) },
        }
    }
}
/// Closed vocabulary of count names recorded at store points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoolCount {
    /// Input-row or input-item count.
    RowsIn,
    /// Output-row or output-item count.
    RowsOut,
}

impl From<PoolCount> for CountName {
    fn from(count: PoolCount) -> Self {
        match count {
            PoolCount::RowsIn => const { instrumentation::count_literal(constants::COUNT_ROWS_IN) },
            PoolCount::RowsOut => {
                const { instrumentation::count_literal(constants::COUNT_ROWS_OUT) }
            }
        }
    }
}
