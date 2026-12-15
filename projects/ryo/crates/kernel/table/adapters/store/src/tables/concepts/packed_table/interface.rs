//! Operations for packed table.
use super::types::PackedTable;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::types::{FileRenumbering, WordRenumbering};

/// Remap carried tables into a worker’s file and symbol namespaces.
pub(crate) trait PackedTableServicePort {
    /// Reader bound to a shared immutable block.
    type Reader: StoredReadServicePort + 'static;
    /// Open the reader without allocating or decoding columns.
    fn inspect(&self, packed: &PackedTable) -> Self::Reader;
    /// Translate packed values using the receiving worker’s mappings.
    fn receive(
        &self,
        packed: &PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable;
}
