//! Encode worker columns for transport.
use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::concepts::worker_table::interface::FillColumns;
use crate::tables::concepts::worker_table::types::WorkerTable;
use ryo_table::{CellWord, PackedColumn, TableError};

/// Encode worker columns for transport.
pub(crate) trait PackColumns<C: FillColumns> {
    /// Validate descriptors and encode one transport block.
    fn pack(
        &self,
        table: &WorkerTable<C>,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<PackedTable, TableError>;
}
