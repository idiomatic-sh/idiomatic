//! Opaque column batches and per-thread pool storage types.

use crate::tables::constants::{CLASSES, POOL_CELLS};
use rustc_hash::FxHashMap;
use ryo_table::CellWord;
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
}

/// Per-thread column buckets, share stack, and cached outer column lists.
#[derive(Debug)]
pub(crate) struct ThreadPool {
    /// Power-of-two size-class column buckets.
    pub buckets: [Vec<Vec<CellWord>>; CLASSES],
    /// Total pooled cell capacity retained across `buckets`.
    pub cells: CellBudget,
    /// Active pooled cell capacity limit for this thread.
    pub limit: CellBudget,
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
            limit: CellBudget(POOL_CELLS),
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

/// Shared map of per-thread column pool slots owned by one `ColumnPoolService` instance.
#[derive(Debug, Default)]
pub(crate) struct PoolRegistry(pub Arc<RwLock<FxHashMap<ThreadId, Arc<Mutex<ThreadSlot>>>>>);

impl Clone for PoolRegistry {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// Internal column vector batch owned by `PoolColumns`.
#[derive(Debug, Default)]
pub(super) struct PoolColumnsStorage {
    /// Pooled column buffers.
    pub columns: Vec<Vec<CellWord>>,
}

/// A table's list of columns, as the pool hands out and reclaims it.
#[derive(Debug, Default)]
pub struct PoolColumns(PoolColumnsStorage);

impl From<PoolColumnsStorage> for PoolColumns {
    fn from(storage: PoolColumnsStorage) -> Self {
        Self(storage)
    }
}

impl From<PoolColumns> for PoolColumnsStorage {
    fn from(columns: PoolColumns) -> Self {
        columns.0
    }
}

impl AsRef<PoolColumnsStorage> for PoolColumns {
    fn as_ref(&self) -> &PoolColumnsStorage {
        &self.0
    }
}

impl AsMut<PoolColumnsStorage> for PoolColumns {
    fn as_mut(&mut self) -> &mut PoolColumnsStorage {
        &mut self.0
    }
}
