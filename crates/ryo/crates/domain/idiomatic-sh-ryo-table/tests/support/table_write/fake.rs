//! Row, column and answer writers for the private table fixture.
use super::super::stored_read::fake::{CountingAnswers, ordinal};
use super::super::table_read::fake::{Contents, LocalTable};
use super::super::tables::recorder::{Crossings, add};
use crate::subject::table::service as table;
use crate::subject::{
    AnswerLocation, AnswerWrite, CellWord, ColumnNumber, ColumnRead as _, RowNumber, Shape,
    TableError, TableFill, TableRead, TableWrite,
};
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
        let mut cols = Vec::with_capacity(table::columns(shape).len());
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
        let width = table::columns(&self.shape).len();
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
    /// Copy selected rows through a single cursor per selected column.
    fn copy<R>(
        &mut self,
        from: &impl TableRead,
        rows: &R,
        columns: impl Iterator<Item = ColumnNumber>,
        count: usize,
    ) where
        R: Iterator<Item = RowNumber> + Clone,
    {
        add(&self.counters.set_calls, 1);
        for (dst, column) in self.cols.iter_mut().zip(columns) {
            let cursor = from.column(column);
            dst.extend(rows.clone().map(|row| cursor.at(row)));
            add(&self.counters.gathered_cells, count);
        }
        self.rows += count;
    }
}
impl TableFill for CountingWriter {
    fn column(&mut self, cells: Vec<CellWord>) {
        self.cols.push(cells);
    }
    fn take(&mut self) -> Vec<CellWord> {
        self.spare.pop().unwrap_or_default()
    }
}
impl TableWrite for CountingWriter {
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
    fn column(&mut self, cells: Vec<CellWord>) {
        assert_eq!(self.rows, cells.len(), "adopted column dimensions");
        self.cols.push(cells);
    }
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]) {
        self.copy(
            from,
            &rows.iter().copied(),
            columns.iter().copied(),
            rows.len(),
        );
    }
    fn append(&mut self, from: &impl TableRead) {
        let count = usize::from(from.rows());
        self.copy(
            from,
            &(0..count).map(|row| ordinal(row).into()),
            (0..usize::from(from.width())).map(|column| ordinal(column).into()),
            count,
        );
    }
    fn finish(self) -> Self::Table {
        assert_eq!(
            self.cols.len(),
            table::columns(&self.shape).len(),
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
impl TableWrite for CountingAnswerWriter {
    type Table = CountingAnswers;
    fn row(&mut self, cells: &[CellWord]) {
        self.answer(
            cells.into(),
            AnswerLocation {
                line: 0.into(),
                column: 0.into(),
            },
        );
    }
    fn column(&mut self, cells: Vec<CellWord>) {
        assert_eq!(
            self.0.data.len(),
            cells.len(),
            "one answer per supplied word"
        );
        for ((row, _), word) in self.0.data.iter_mut().zip(cells) {
            let mut expanded = std::mem::take(row).into_vec();
            expanded.push(word);
            *row = expanded.into_boxed_slice();
        }
    }
    fn gather(&mut self, from: &impl TableRead, rows: &[RowNumber], columns: &[ColumnNumber]) {
        for &row in rows {
            let words = columns
                .iter()
                .map(|&column| from.column(column).at(row))
                .collect();
            self.answer(
                words,
                AnswerLocation {
                    line: 0.into(),
                    column: 0.into(),
                },
            );
        }
    }
    fn append(&mut self, from: &impl TableRead) {
        let columns: Vec<_> = (0..usize::from(from.width()))
            .map(|column| ordinal(column).into())
            .collect();
        let rows: Vec<_> = (0..usize::from(from.rows()))
            .map(|row| ordinal(row).into())
            .collect();
        self.gather(from, &rows, &columns);
    }
    fn finish(self) -> Self::Table {
        self.0
    }
}
impl AnswerWrite for CountingAnswerWriter {
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.0.data.push((words, location));
    }
}
