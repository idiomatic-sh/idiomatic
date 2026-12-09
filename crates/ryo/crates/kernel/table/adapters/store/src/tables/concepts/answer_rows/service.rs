//! `AnswerWrite` and `StoredRead` implementations for packed answer rows.

use super::types::{AnswerRows, AnswerRowsWriter, LocatedAnswer};
use crate::tables::constants::NULL_WORD;
use ryo_table::table::service::columns;
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber,
    Shape, StoredRead,
};

/// Number of trailing location columns (`line`, `column`) appended to answer shapes.
const LOCATION_COLUMNS: usize = 2;

/// Opens a new answer writer for `shape` with reserved room for `room` rows.
#[must_use = "discarding the writer drops its reserved answer buffer"]
pub(crate) fn writer(shape: Shape, room: RowCount) -> AnswerRowsWriter {
    AnswerRowsWriter::with_room(shape, room)
}

impl AnswerWrite for AnswerRowsWriter {
    type Table = AnswerRows;

    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.push(LocatedAnswer { words, location });
    }

    fn finish(self) -> Self::Table {
        self.into_rows()
    }
}

impl StoredRead for AnswerRows {
    fn width(&self) -> Count {
        let base = columns(self.shape()).len();
        Count::from(base.saturating_add(LOCATION_COLUMNS))
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let declared = columns(self.shape());
        declared
            .get(index)
            .map_or(CellKind::Number, |shape_column| shape_column.kind)
    }

    fn rows(&self) -> RowCount {
        RowCount::from(self.entries().len())
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let row_index = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let Some(entry) = self.entries().get(row_index) else {
            return NULL_WORD;
        };
        let col_index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let base = columns(self.shape()).len();
        if col_index < base {
            entry.words.get(col_index).copied().unwrap_or(NULL_WORD)
        } else if col_index == base {
            CellWord::from(u64::from(u32::from(entry.location.line)))
        } else if col_index == base + 1 {
            CellWord::from(u64::from(u32::from(entry.location.column)))
        } else {
            NULL_WORD
        }
    }
}
