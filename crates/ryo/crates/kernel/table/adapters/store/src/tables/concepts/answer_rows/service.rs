//! `AnswerWrite` and `StoredRead` implementations for packed answer rows.

use super::types::{
    AnswerRows, AnswerRowsStorage, AnswerRowsWriter, AnswerRowsWriterStorage, LocatedAnswer,
};
use crate::tables::constants::NULL_WORD;
use ryo_table::table::service::columns;
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber,
    Shape, StoredRead,
};

/// Number of trailing location columns (`line`, `column`) appended to answer shapes.
const LOCATION_COLUMNS: usize = 2;

impl AnswerRows {
    /// Wraps finished answer rows with their declared shape.
    pub(crate) fn from_parts(shape: Shape, rows: Box<[LocatedAnswer]>) -> Self {
        Self::from(AnswerRowsStorage { shape, rows })
    }

    /// Borrows the declared shape of these answer rows.
    pub(crate) fn shape(&self) -> &Shape {
        &self.as_ref().shape
    }

    /// Borrows the kept located answer rows.
    pub(crate) fn entries(&self) -> &[LocatedAnswer] {
        &self.as_ref().rows
    }
}

impl AnswerRowsWriter {
    /// Opens a writer with capacity for `room` answer rows.
    pub(crate) fn with_room(shape: Shape, room: RowCount) -> Self {
        Self::from(AnswerRowsWriterStorage {
            shape,
            rows: Vec::with_capacity(usize::from(room)),
        })
    }

    /// Appends one located answer row.
    pub(crate) fn push(&mut self, entry: LocatedAnswer) {
        self.as_mut().rows.push(entry);
    }

    /// Seals accumulated rows into sendable `AnswerRows`.
    pub(crate) fn into_rows(self) -> AnswerRows {
        let storage = AnswerRowsWriterStorage::from(self);
        AnswerRows::from_parts(storage.shape, storage.rows.into_boxed_slice())
    }
}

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
