//! Worker dependencies passed together at construction.
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::worker_table::interface::FillColumns;
use std::rc::Rc;
/// Bound operations and worker share guard.
pub(crate) struct StoreParts<C: FillColumns, D, W, B, S, A, R> {
    /// Shared worker context holding pool, instruments, room, index, column, and population services once.
    pub context: Rc<C>,
    /// Row deduplication and distinct-key service.
    pub distinct: D,
    /// Table writer, filler, and fill-validation service.
    pub writers: W,
    /// Table packing service converting worker tables into sendable `PackedTable`s.
    pub packs: B,
    /// Prepare worker-local handles retaining the supplied schema.
    pub shapes: S,
    /// Open the worker’s answer writer with space for located rows.
    pub answers: A,
    /// Apply file and word maps while receiving a packed block.
    pub receiver: R,
    /// Active pool share guard restored when this store drops.
    pub _share: <C::Pool as ColumnPool>::Share,
}
