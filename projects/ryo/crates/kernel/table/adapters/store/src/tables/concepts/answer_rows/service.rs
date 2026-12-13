//! `AnswerWrite` and `StoredRead` implementations for packed answer rows.

use super::interface::Answers;
use super::types::{AnswerRows, AnswerRowsWriter, LocatedAnswer};
use crate::tables::concepts::worker_room::interface::RowMeasurement as _;

use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;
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
        Self { shape, rows }
    }

    /// Borrows the declared shape of these answer rows.
    fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Borrows the kept located answer rows.
    fn entries(&self) -> &[LocatedAnswer] {
        &self.rows
    }
}

impl AnswerRowsWriter {
    /// Opens a writer with capacity for `room` answer rows.
    pub(crate) fn with_room(shape: Shape, room: RowCount) -> Self {
        Self {
            shape,
            rows: Vec::with_capacity(usize::from(room)),
        }
    }

    /// Appends one located answer row.
    fn push(&mut self, entry: LocatedAnswer) {
        self.rows.push(entry);
    }

    /// Seals accumulated rows into sendable `AnswerRows`.
    fn into_rows(self) -> AnswerRows {
        AnswerRows::from_parts(self.shape, self.rows.into_boxed_slice())
    }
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

/// Open the worker’s answer writer with space for located rows.
#[derive(Debug)]
pub struct AnswerService<I> {
    /// Measures answer allocation.
    instruments: I,
}

impl<I> AnswerService<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the recorder when the worker opens.
    #[must_use = "the worker needs this service to perform table operations"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: instrumentation::Instruments> Answers for AnswerService<I> {
    /// Open the worker’s answer writer with space for located rows.
    fn open(&self, shape: &Shape, room: RowCount) -> AnswerRowsWriter {
        let start = self.instruments.enter(StorePoint::TablesAnswers.into());
        let output = AnswerRowsWriter::with_room(shape.clone(), room);
        self.instruments.leave_rows(start, room, room);
        output
    }
}
