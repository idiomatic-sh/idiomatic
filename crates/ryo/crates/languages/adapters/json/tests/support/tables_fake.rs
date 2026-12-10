//! Pooled `TableFill` test double owned by `idiomatic-sh-ryo-json` integration tests.

use ryo_language::{CellWord, TableFill};

/// Columnar sink implementing `TableFill` with buffer reuse across files.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed by the most recent fill in column order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Reusable column buffers handed back through `take`.
    pub(crate) pool: Vec<Vec<CellWord>>,
    /// Number of `column()` calls recorded.
    pub(crate) column_calls: usize,
}

impl ColumnSink {
    /// Clears emitted columns while retaining their heap buffers in the pool for reuse in stable order.
    pub(crate) fn recycle(&mut self) {
        self.column_calls = 0;
        for mut col in self.columns.drain(..).rev() {
            col.clear();
            self.pool.push(col);
        }
    }
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.pool.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.column_calls += 1;
        self.columns.push(cells);
    }
}
