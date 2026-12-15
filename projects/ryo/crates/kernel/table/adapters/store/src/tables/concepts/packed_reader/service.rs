//! Read cells directly from the encoded block.
use super::interface::PackedReaderServicePort;
use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::concepts::packed_words::types::PackedCell;
use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellKind, CellWord, Count, RowCount, RowNumber},
};

/// Keeps the canonical shape and encoded column handles alive.
pub(super) struct PackedReaderService {
    /// Shared block to read.
    block: PackedTable,
}
impl PackedReaderService {
    /// Measure opening once, outside cell loops.
    pub(super) fn new(block: &PackedTable, kit: &impl Instruments) -> Self {
        kit.measure_leaf(StorePoint::PackedOpen.into(), || Self {
            block: block.clone(),
        })
    }
}
impl PackedReaderServicePort for PackedReaderService {
    fn block(&self) -> &PackedTable {
        &self.block
    }
}
impl StoredReadServicePort for PackedReaderService {
    fn width(&self) -> Count {
        Count::from(self.block().shape.as_ref().len())
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.block()
            .shape
            .as_ref()
            .get(index)
            .map_or(CellKind::Number, |decl| decl.kind)
    }

    fn rows(&self) -> RowCount {
        self.block().rows
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        if !usize::try_from(u32::from(row)).is_ok_and(|idx| idx < usize::from(self.block().rows)) {
            return NULL_WORD;
        }
        let col_index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.block()
            .columns
            .get(col_index)
            .map_or(NULL_WORD, |stored| {
                CellWord::from(PackedCell(&stored.words, row))
            })
    }
}
