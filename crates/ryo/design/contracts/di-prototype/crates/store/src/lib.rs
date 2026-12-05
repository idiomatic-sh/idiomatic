//! Two layouts behind one contract: rows (row-major, one vector per table) and columns (one
//! vector per column). Both recycle vectors through a per-worker pool, so neither is `Send`.

use std::marker::PhantomData;
use std::rc::Rc;
use table::{
    CellWord, ColumnCount, ColumnNumber, RowCount, RowNumber, StoreFactory, TableRead, TableWrite,
    Tables,
};

/// Marks a store as bound to its thread, as our pools are (released on the thread that made them).
type ThreadBound = PhantomData<Rc<()>>;

// ---------------- rows ----------------

#[derive(Default)]
pub struct RowStores;

impl StoreFactory for RowStores {
    type Store = RowStore;
    fn worker(&self) -> RowStore {
        RowStore { pool: Vec::new(), _thread: PhantomData }
    }
}

/// Never crosses threads; this does not compile:
/// ```compile_fail
/// fn send<T: Send>() {}
/// send::<store::RowStore>();
/// ```
pub struct RowStore {
    pool: Vec<Vec<CellWord>>,
    _thread: ThreadBound,
}

pub struct RowTable {
    cells: Vec<CellWord>,
    width: usize,
}

pub struct RowWriter {
    cells: Vec<CellWord>,
    width: usize,
}

#[derive(Clone, Copy)]
pub struct RowReader<'t> {
    cells: &'t [CellWord],
    width: usize,
}

impl Tables for RowStore {
    type Table = RowTable;
    type Reader<'t> = RowReader<'t>;
    type Writer = RowWriter;
    fn write(&mut self, columns: ColumnCount) -> RowWriter {
        RowWriter { cells: self.pool.pop().unwrap_or_default(), width: columns.0 }
    }
    fn read<'t>(&self, table: &'t RowTable) -> RowReader<'t> {
        RowReader { cells: &table.cells, width: table.width }
    }
    fn release(&mut self, table: RowTable) {
        let mut cells = table.cells;
        cells.clear();
        self.pool.push(cells);
    }
}

impl TableWrite for RowWriter {
    type Table = RowTable;
    fn row(&mut self, cells: &[CellWord]) {
        self.cells.extend_from_slice(cells);
    }
    fn finish(self) -> RowTable {
        RowTable { cells: self.cells, width: self.width }
    }
}

impl TableRead for RowReader<'_> {
    fn rows(&self) -> RowCount {
        RowCount(self.cells.len().checked_div(self.width).unwrap_or(0))
    }
    #[inline]
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.cells[row.0 * self.width + column.0]
    }
}

// ---------------- columns ----------------

#[derive(Default)]
pub struct ColumnStores;

impl StoreFactory for ColumnStores {
    type Store = ColumnStore;
    fn worker(&self) -> ColumnStore {
        ColumnStore { pool: Vec::new(), _thread: PhantomData }
    }
}

pub struct ColumnStore {
    pool: Vec<Vec<CellWord>>,
    _thread: ThreadBound,
}

pub struct ColumnTable {
    columns: Vec<Vec<CellWord>>,
    rows: usize,
}

pub struct ColumnWriter {
    columns: Vec<Vec<CellWord>>,
    rows: usize,
}

#[derive(Clone, Copy)]
pub struct ColumnReader<'t> {
    columns: &'t [Vec<CellWord>],
    rows: usize,
}

impl Tables for ColumnStore {
    type Table = ColumnTable;
    type Reader<'t> = ColumnReader<'t>;
    type Writer = ColumnWriter;
    fn write(&mut self, columns: ColumnCount) -> ColumnWriter {
        let columns = (0..columns.0).map(|_| self.pool.pop().unwrap_or_default()).collect();
        ColumnWriter { columns, rows: 0 }
    }
    fn read<'t>(&self, table: &'t ColumnTable) -> ColumnReader<'t> {
        ColumnReader { columns: &table.columns, rows: table.rows }
    }
    fn release(&mut self, table: ColumnTable) {
        for mut column in table.columns {
            column.clear();
            self.pool.push(column);
        }
    }
}

impl TableWrite for ColumnWriter {
    type Table = ColumnTable;
    fn row(&mut self, cells: &[CellWord]) {
        for (column, cell) in self.columns.iter_mut().zip(cells) {
            column.push(*cell);
        }
        self.rows += 1;
    }
    fn finish(self) -> ColumnTable {
        ColumnTable { columns: self.columns, rows: self.rows }
    }
}

impl TableRead for ColumnReader<'_> {
    fn rows(&self) -> RowCount {
        RowCount(self.rows)
    }
    #[inline]
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.columns[column.0][row.0]
    }
}
