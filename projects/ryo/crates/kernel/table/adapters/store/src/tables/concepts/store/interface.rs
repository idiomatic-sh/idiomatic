//! Encode worker columns for transport.

use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::concepts::worker_table::types::TableStorage;
use ryo_table::{CellWord, Count, PackedColumn, RowCount, Shape, TableError};

/// Encode worker columns for transport.
pub(crate) trait PackColumns {
    /// Packs one descriptor per column of `storage`, checking actual consumed descriptor count and lengths.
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
