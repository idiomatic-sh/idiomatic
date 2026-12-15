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
