//! Test `TableFill` double capturing written column vectors with optional spare-buffer recycling.

use ryo_language::{CellWord, TableFill};

/// Column-buffered `TableFill` sink with spare-vector reuse and crossing counts.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Completed column buffers in declaration order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Recycled spare buffers handed back to `take` on subsequent fills.
    pub(crate) spare: Vec<Vec<CellWord>>,
    /// Number of `take` calls since creation or the last recycle.
    pub(crate) takes: usize,
    /// Number of `column` calls since creation or the last recycle.
    pub(crate) puts: usize,
}

impl ColumnSink {
    /// Reclaims filled column vectors into `spare` with capacity preserved for the next fill.
    pub(crate) fn recycle(&mut self) {
        self.takes = 0_usize;
        self.puts = 0_usize;
        while let Some(mut column) = self.columns.pop() {
            column.clear();
            self.spare.push(column);
        }
    }
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.takes = self.takes.saturating_add(1_usize);
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.puts = self.puts.saturating_add(1_usize);
        self.columns.push(cells);
    }
}
