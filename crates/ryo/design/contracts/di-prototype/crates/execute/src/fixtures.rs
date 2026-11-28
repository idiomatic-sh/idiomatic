//! One recording fake for all three shapes: implements the static contract only; shape C gets
//! the object-safe form from `table`'s blanket impl.

use crate::ports::{Matcher, Screen, WIDTH};
use table::{CellWord, ColumnCount, ColumnNumber, RowCount, RowNumber, StoreFactory, TableRead, TableWrite, Tables};

pub struct Recording;
#[derive(Default)]
pub struct RecordingStore {
    pub released: Vec<Vec<u64>>,
}
pub struct Rows(Vec<CellWord>);
#[derive(Clone, Copy)]
pub struct RowsRead<'t>(&'t [CellWord]);

impl StoreFactory for Recording {
    type Store = RecordingStore;
    fn worker(&self) -> RecordingStore {
        RecordingStore::default()
    }
}
impl Tables for RecordingStore {
    type Table = Rows;
    type Reader<'t> = RowsRead<'t>;
    type Writer = Rows;
    fn write(&mut self, _: ColumnCount) -> Rows {
        Rows(Vec::new())
    }
    fn read<'t>(&self, table: &'t Rows) -> RowsRead<'t> {
        RowsRead(&table.0)
    }
    fn release(&mut self, table: Rows) {
        self.released.push(table.0.iter().map(|cell| cell.0).collect());
    }
}
impl TableWrite for Rows {
    type Table = Rows;
    fn row(&mut self, cells: &[CellWord]) {
        self.0.extend_from_slice(cells);
    }
    fn finish(self) -> Rows {
        self
    }
}
impl TableRead for RowsRead<'_> {
    fn rows(&self) -> RowCount {
        RowCount(self.0.len() / WIDTH.0)
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.0[row.0 * WIDTH.0 + column.0]
    }
}

pub struct All;
impl Screen for All {
    fn keep(&self, _: &str) -> bool {
        true
    }
}
pub struct Todo;
impl Matcher for Todo {
    fn find(&self, line: &str) -> Option<usize> {
        line.find("TODO")
    }
}

pub const TWO_TODOS: &str = "a\n  TODO b\nc TODO\n";
/// line, column, length, rule; for each of the two matches, in one released table.
pub fn two_todo_rows() -> Vec<Vec<u64>> {
    vec![vec![1, 2, 8, 1, 2, 2, 6, 1]]
}
