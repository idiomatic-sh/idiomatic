//! Stateful lazy writer handle that defers `Tables::write` until the first emitted row.
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Output writer that defers `Tables::write` until the first row or non-empty batch is emitted.
/// Returning zero rows skips `store.write`, `writer.finish`, and `store.release` completely.
pub(crate) struct LazyWriter<'a, S>
where
    S: Tables,
{
    /// Worker table store used to open or release the underlying writer on demand.
    pub(super) store: &'a mut S,
    /// Prepared output schema borrowed from `WorkerStorage::prepared_shapes`.
    pub(super) shape: &'a S::Prepared,
    /// Initial row capacity hint passed to `Tables::write` if opened.
    pub(super) room: RowCount,
    /// Underlying store writer, opened lazily on first emitted row.
    pub(super) inner: Option<S::Writer>,
}
