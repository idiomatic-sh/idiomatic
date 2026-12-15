//! Read the original typed cells, then the line and column.
use super::super::answer_rows::types::LocatedAnswer;
use super::interface::AnswerReaderServicePort;
use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellKind, CellWord, Count, RowCount, RowNumber},
};

/// Number of trailing location columns (line and column).
const LOCATION_COLUMNS: usize = 2;

/// Immutable published answers.
pub(super) struct AnswerReaderService {
    /// Declared answer columns.
    shape: Shape,
    /// Sealed located answer rows.
    rows: Box<[LocatedAnswer]>,
}
impl AnswerReaderService {
    /// Measure opening once, outside cell loops.
    pub(super) fn new(shape: Shape, rows: Box<[LocatedAnswer]>, kit: &impl Instruments) -> Self {
        kit.measure_leaf(StorePoint::AnswerReaderOpen.into(), || Self { shape, rows })
    }
}
impl AnswerReaderServicePort for AnswerReaderService {
    fn shape(&self) -> &Shape {
        &self.shape
    }
    fn entries(&self) -> &[LocatedAnswer] {
        &self.rows
    }
}
impl StoredReadServicePort for AnswerReaderService {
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
