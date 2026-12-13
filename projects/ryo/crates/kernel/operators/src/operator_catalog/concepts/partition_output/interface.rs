//! Write endpoints prefixed with their partition keys.
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use ryo_table::{CellKind, CellWord, RowNumber};

/// Write endpoints prefixed with their partition keys.
pub(crate) trait PartitionOutput {
    /// Write one partitioned result directly from its representative input row.
    fn emit_partitioned(
        &self,
        writer: &mut impl RowWrite,
        kinds: &[CellKind],
        first: RowNumber,
        origin: CellWord,
        destination: CellWord,
    );
}
