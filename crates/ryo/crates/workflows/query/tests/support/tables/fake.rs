//! Shared fake `Tables` / `StoreFactory` / `TableFill` double for unit tests, integration tests, and replays.
//!
//! Paired with `tests/support/tables/builder.rs` under `test-table-stores`.

mod builder;

use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count, MatchedRows,
    PackTables, PackedColumn, RowCount, RowHit, RowNumber, StoreFactory, StoredRead, TableColumns,
    TableError, TableFill, TableRead, TableWrite, WorkerShare,
};

/// Minimal stored answer rows backing fake `Scan` and `CrossFile` outputs.
#[derive(Clone, Debug, Default)]
pub(crate) struct TestTable {
    /// Payload column kinds.
    pub kinds: Vec<CellKind>,
    /// Rows of `(cells, line, column)`.
    pub rows: Vec<(Vec<CellWord>, u32, u32)>,
}

impl StoredRead for TestTable {
    fn width(&self) -> Count {
        Count::from(self.kinds.len().saturating_add(2_usize))
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.kinds.get(idx).copied().unwrap_or(CellKind::Number)
    }

    fn rows(&self) -> RowCount {
        RowCount::from(self.rows.len())
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some((cells, line, col)) = self.rows.get(row_idx) else {
            return CellWord::from(u64::MAX);
        };
        if let Some(&word) = cells.get(col_idx) {
            return word;
        }
        if col_idx == cells.len() {
            CellWord::from(u64::from(*line))
        } else {
            CellWord::from(u64::from(*col))
        }
    }
}

/// Minimal column cursor for [`TestReader`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct TestCursor;

impl ColumnRead for TestCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

/// Minimal empty table reader for [`Store`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct TestReader;

impl StoredRead for TestReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }

    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }

    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }

    fn cell(&self, _row: RowNumber, _column: ColumnNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

impl TableColumns for TestReader {
    type Cursor<'c>
        = TestCursor
    where
        Self: 'c;

    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        TestCursor
    }
}

impl TableRead for TestReader {
    fn matching(&self, _column: ColumnNumber, _key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
    }

    fn rows_of(&self, _column: ColumnNumber, _key: CellWord) -> MatchedRows<'_> {
        MatchedRows(&[])
    }

    fn find(
        &self,
        _column: ColumnNumber,
        _key: CellWord,
        _hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        RowHit::Miss
    }
}

/// Minimal writer/filler for [`Store`] that also records filled columns for host-table tests.
#[derive(Default)]
pub(crate) struct TestWriter {
    /// Captured column buffers pushed via [`TableFill::column`].
    pub columns: Vec<Vec<CellWord>>,
}

impl TableFill for TestWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
}

impl TableWrite for TestWriter {
    type Table = TestTable;

    fn row(&mut self, _cells: &[CellWord]) {}

    fn column(&mut self, _cells: Vec<CellWord>) {}

    fn gather(
        &mut self,
        _from: &impl TableColumns,
        _rows: &[RowNumber],
        _columns: &[ColumnNumber],
    ) {
    }

    fn append(&mut self, _from: &impl TableColumns) {}

    fn finish(self) -> Self::Table {
        TestTable::default()
    }
}

impl AnswerWrite for TestWriter {
    type Table = TestTable;

    fn answer(&mut self, _words: Box<[CellWord]>, _location: AnswerLocation) {}

    fn finish(self) -> Self::Table {
        TestTable::default()
    }
}

/// Minimal `Tables` and `StoreFactory` double returning [`TestTable`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Store;

impl PackTables for Store {
    type Table = TestTable;
    type Packed = TestTable;

    fn columns<'t>(&self, _table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        TestReader
    }

    fn pack(
        &mut self,
        _table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(TestTable::default())
    }
}

impl StoreFactory for Store {
    type Store = Self;

    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self
    }
}
