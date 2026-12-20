//! Row, column and answer writers for the private table fixture.
use super::super::stored_read::fake::CountingAnswers;
use super::super::table_read::fake::{Contents, LocalTable};
use super::super::tables::recorder;
use super::super::tables::recorder::Crossings;
use crate::subject::answer_write::interface::AnswerWriteServicePort;
use crate::subject::table::errors::TableError;
use crate::subject::table::schema::Shape;
use crate::subject::table::types::{AnswerLocation, CellWord, RowCount};
use crate::subject::table_fill::interface::TableFillServicePort;
use crate::subject::table_write::interface::TableWriteServicePort;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use std::rc::Rc;
use std::sync::Arc;

/// Owns a set of output columns while a fixture operation writes.
pub(crate) struct CountingWriter {
    /// Prepared logical shape.
    shape: Shape,
    /// Columns adopted in schema order.
    cols: Vec<Vec<CellWord>>,
    /// Number of logical rows.
    rows: usize,
    /// Pool available for moved columns.
    spare: Vec<Vec<CellWord>>,
    /// The original worker's counters.
    counters: Arc<Crossings>,
}
impl CountingWriter {
    /// Reattach spare buffers for the next fill of this shape.
    pub(crate) fn adopt_spares(&mut self, spares: Vec<Vec<CellWord>>) {
        self.spare = spares;
    }
    /// Reserve only the prefix copied by this writer.
    pub(crate) fn new(
        shape: &Shape,
        room: usize,
        prefix: usize,
        pool: &mut Vec<Vec<CellWord>>,
        counters: &Arc<Crossings>,
    ) -> Self {
        let mut cols = Vec::with_capacity(shape.as_ref().len());
        for _ in 0..prefix {
            let mut cells = pool.pop().unwrap_or_default();
            cells.reserve(room);
            cols.push(cells);
        }
        Self {
            shape: shape.clone(),
            cols,
            rows: 0,
            spare: std::mem::take(pool),
            counters: Arc::clone(counters),
        }
    }
    /// Validate the language provider's output dimensions before binding its words.
    pub(crate) fn validate(mut self) -> Result<Rc<LocalTable>, TableError> {
        let width = self.shape.as_ref().len();
        if self.cols.is_empty() {
            self.cols.resize_with(width, Vec::new);
        }
        if self.cols.len() != width {
            return Err(TableError::WrongColumnCount {
                filled: self.cols.len().into(),
                shape: width.into(),
            });
        }
        let rows = self.cols.first().map_or(0, Vec::len);
        if self.cols.iter().any(|column| column.len() != rows) {
            return Err(TableError::UnequalColumnLengths);
        }
        Ok(LocalTable::new(
            self.shape,
            rows,
            Contents::Filled(self.cols),
            self.counters,
        ))
    }
}
impl FillWriterServicePort for CountingWriter {
    type Validated = Rc<LocalTable>;
    fn filled(self) -> Result<Self::Validated, TableError> {
        self.validate()
    }
}
impl TableFillServicePort for CountingWriter {
    fn column(&mut self, cells: ryo_table::table::types::CellColumn) {
        self.cols.push(cells.0);
    }
    fn take(&mut self) -> ryo_table::table::types::CellColumn {
        ryo_table::table::types::CellColumn(self.spare.pop().unwrap_or_default())
    }
}
impl TableWriteServicePort for CountingWriter {
    type Table = Rc<LocalTable>;
    fn row(&mut self, cells: &[CellWord]) {
        assert_eq!(
            cells.len(),
            self.cols.len(),
            "input row matches written prefix"
        );
        for (col, &word) in self.cols.iter_mut().zip(cells) {
            col.push(word);
        }
        self.rows += 1;
    }
    fn column(&mut self, cells: ryo_table::table::types::CellColumn) {
        assert_eq!(self.rows, cells.len(), "adopted column dimensions");
        self.cols.push(cells.0);
    }
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        let count = usize::from(rows);
        recorder::add(&self.counters.set_calls, 1);
        for (dst, words) in self.cols.iter_mut().zip(columns) {
            let before = dst.len();
            dst.extend(words);
            assert_eq!(dst.len() - before, count);
            recorder::add(&self.counters.gathered_cells, count);
        }
        self.rows += count;
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        self.gather(columns, rows);
    }
    fn finish(self) -> Self::Table {
        assert_eq!(
            self.cols.len(),
            self.shape.as_ref().len(),
            "all columns installed"
        );
        LocalTable::new(
            self.shape,
            self.rows,
            Contents::Written(self.cols),
            self.counters,
        )
    }
}

/// Answer writer retains the caller's boxed row and its location.
pub(crate) struct CountingAnswerWriter(CountingAnswers);
impl CountingAnswerWriter {
    /// Reserve the kept rows.
    pub(crate) fn new(shape: &Shape, count: usize) -> Self {
        Self(CountingAnswers {
            shape: shape.clone(),
            data: Vec::with_capacity(count),
        })
    }
}
impl AnswerWriteServicePort for CountingAnswerWriter {
    type Table = CountingAnswers;
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.0.data.push((words, location));
    }
    fn finish(self) -> Self::Table {
        self.0
    }
}
