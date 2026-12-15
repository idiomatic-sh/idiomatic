//! Packed storage accessible without copying its encoded columns.
use crate::tables::concepts::packed_table::types::PackedTable;

/// Borrow the block and read its cells by ordinal.
pub(crate) trait PackedReaderServicePort {
    /// Immutable encoded backing used for positional reads.
    fn block(&self) -> &PackedTable;
}
