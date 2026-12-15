//! `AnswerWriteServicePort` and `StoredReadServicePort` implementations for packed answer rows.

use super::types::{AnswerReader, AnswerRowsWriter, LocatedAnswer};

use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;

use ryo_table::answer_write::interface::AnswerWriteServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;

/// Number of trailing location columns (`line`, `column`) appended to answer shapes.
const LOCATION_COLUMNS: usize = 2;

impl AnswerReader {
    /// Wraps finished answer rows with their declared shape.
    fn from_parts(shape: Shape, rows: Box<[LocatedAnswer]>) -> Self {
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

    /// Seals accumulated rows into sendable `AnswerReader`.
    fn into_rows(self) -> AnswerReader {
        AnswerReader::from_parts(self.shape, self.rows.into_boxed_slice())
    }
}

impl AnswerWriteServicePort for AnswerRowsWriter {
    type Table = AnswerReader;

    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.push(LocatedAnswer { words, location });
    }

    fn finish(self) -> Self::Table {
        self.into_rows()
    }
}

impl StoredReadServicePort for AnswerReader {
    fn width(&self) -> Count {
        let base = self.shape().as_ref().len();
        Count::from(base.saturating_add(LOCATION_COLUMNS))
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let declared = self.shape().as_ref();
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
        let base = self.shape().as_ref().len();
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

use instrumentation::Instruments;

use super::interface::AnswerRowsServicePort;

/// Allocate located answer rows for publication.
pub(super) struct AnswerRowsService<I>
where
    I: Instruments,
{
    /// Injected instruments.
    instruments: I,
}
impl<I> AnswerRowsService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I> AnswerRowsServicePort for AnswerRowsService<I>
where
    I: Instruments,
{
    type Answers = AnswerReader;
    type Writer = AnswerRowsWriter;
    fn open(&self, shape: &Shape, room: RowCount) -> Self::Writer {
        let count = |name: crate::tables::types::StoreCount| instrumentation::MeasurementCount {
            name: name.into(),
            value: u64::try_from(usize::from(room)).unwrap_or(u64::MAX).into(),
        };
        self.instruments.measure_with_counts(
            StorePoint::TablesAnswers.into(),
            &[
                count(crate::tables::types::StoreCount::RowsIn),
                count(crate::tables::types::StoreCount::RowsOut),
            ],
            || AnswerRowsWriter::with_room(shape.clone(), room),
        )
    }
}
