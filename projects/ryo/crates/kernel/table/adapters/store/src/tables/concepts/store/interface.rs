//! Operations for store.
use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::concepts::worker_table::types::TableStorage;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;

use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowCount;

/// Pack selected columns of a worker table.
pub(crate) trait StoreServicePort {
    /// Validate the descriptor count and encode each requested column.
    fn pack_columns(
        &self,
        storage: &TableStorage,
        shape: &Shape,
        width: Count,
        rows: RowCount,
        origin: CellWord,
        descriptors: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError>;
}

/// Worker-local operations chosen together when wiring the store.
pub(crate) struct Operations<D, S, R, W, A> {
    /// Group rows and keys.
    pub distinct: D,
    /// Prepare shapes.
    pub shapes: S,
    /// Borrow worker readers.
    pub readers: R,
    /// Open table writers.
    pub writers: W,
    /// Publish located answers.
    pub answers: A,
}
/// Encoding, transport and dictionary dependencies chosen by the worker factory.
pub(crate) struct Transport<E, B, T> {
    /// Encode a compact column.
    pub encoder: E,
    /// Receive and inspect packed blocks.
    pub receiver: B,
    /// Map words into the run namespace.
    pub translator: T,
}
