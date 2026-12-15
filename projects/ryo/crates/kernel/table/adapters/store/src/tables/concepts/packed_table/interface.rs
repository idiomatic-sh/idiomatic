//! Operations for packed table.
use super::types::PackedTable;

use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::WordRenumbering;

/// Remap carried tables into a worker’s file and symbol namespaces.
pub(crate) trait PackedTableServicePort {
    /// Translate packed values using the receiving worker’s mappings.
    fn receive(
        &self,
        packed: &PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable;
}
