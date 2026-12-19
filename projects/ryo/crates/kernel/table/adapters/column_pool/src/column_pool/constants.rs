//! Worker pool limits and measurements.
/// Maximum pooled cell words kept per thread (32 MiB of 8-byte words).
pub(crate) const POOL_CELLS: usize = 1 << 22;

/// Maximum capacity of a single pooled column (`POOL_CELLS / 16`).
pub(crate) const POOL_COLUMN_CAP: usize = POOL_CELLS / 16;

/// Number of power-of-two size classes (`2^0..2^19` cells).
pub(crate) const CLASSES: usize = 20;

/// Maximum cached outer column lists per thread.
pub(crate) const KEEP: usize = 1 << 14;

/// Floor on per-thread cached outer column lists under high worker fan-out.
pub(crate) const MIN_KEEP_LISTS: usize = 256;

/// Maximum outer column-list capacity retained in `COLS`.
pub(crate) const COLUMN_LIST_CAP: usize = 64;

/// Highest size class consulted when opening a column with unknown (`0`) row count (2048 cells = 16 KiB).
pub(crate) const UNKNOWN_ROOM_MAX_CLASS: usize = 11;

/// Wire name for `PoolPoint::PoolTake`.
pub(crate) const POINT_POOL_TAKE: &[u8] = b"store.pool.take";

/// Wire name for `PoolPoint::PoolShare`.
pub(crate) const POINT_POOL_SHARE: &[u8] = b"store.pool.share";

/// Wire name for `PoolPoint::PoolList`.
pub(crate) const POINT_POOL_LIST: &[u8] = b"store.pool.list";

/// Wire name for `PoolPoint::PoolGive`.
pub(crate) const POINT_POOL_GIVE: &[u8] = b"store.pool.give";

/// Wire name for `PoolCount::RowsIn`.
pub(crate) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Wire name for `PoolCount::RowsOut`.
pub(crate) const COUNT_ROWS_OUT: &[u8] = b"rows_out";
