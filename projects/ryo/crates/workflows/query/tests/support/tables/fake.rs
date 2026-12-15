//! Shared fake `Tables` / `StoreFactory` / `TableFill` double for unit tests, integration tests, and replays.
//!
//! Paired with `tests/support/tables/builder.rs` under `test-table-stores`.

mod builder;

use rustc_hash::FxHashMap;
use ryo_table::{table::{types::{AnswerLocation, CellKind, CellWord, Count, MatchedRows, PackedColumn, RowCount, RowHit, RowNumber}, schema::ColumnNumber, errors::TableError}, answer_write::interface::AnswerWriteServicePort as AnswerWrite, column_read::interface::ColumnReadServicePort as ColumnRead, pack_tables::interface::PackTablesServicePort as PackTables, tables::{interface::TablesServicePort as StoreFactory, types::WorkerShare}, stored_read::interface::StoredReadServicePort as StoredRead, table_columns::interface::TableColumnsServicePort as TableColumns, table_fill::interface::TableFillServicePort as TableFill, table_read::interface::TableReadServicePort as TableRead, table_write::interface::TableWriteServicePort as TableWrite};

/// Real in-memory stored rows backing test `Scan` and `CrossFile` tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TestTable {
    /// Payload column kinds.
    pub kinds: Vec<CellKind>,
    /// Rows of `(cells, line, column)`.
    pub rows: Vec<(Vec<CellWord>, u32, u32)>,
    /// Per-column equality lookup index backing [`TableRead::rows_of`].
    pub index: Vec<FxHashMap<u64, Vec<RowNumber>>>,
}

impl TestTable {
    /// Constructs a [`TestTable`] and indexes each payload column for [`TableRead::rows_of`].
    pub(crate) fn from_rows(kinds: Vec<CellKind>, rows: Vec<(Vec<CellWord>, u32, u32)>) -> Self {
        let mut index: Vec<FxHashMap<u64, Vec<RowNumber>>> = Vec::new();
        if !rows.is_empty() {
            index.resize_with(kinds.len(), FxHashMap::default);
            for (row_idx, (cells, _, _)) in rows.iter().enumerate() {
                if let Ok(raw_row) = u32::try_from(row_idx) {
                    let rn = RowNumber::from(raw_row);
                    for (col_idx, &word) in cells.iter().enumerate() {
                        if let Some(col_map) = index.get_mut(col_idx) {
                            col_map.entry(u64::from(word)).or_default().push(rn);
                        }
                    }
                }
            }
        }
        Self { kinds, rows, index }
    }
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

/// Borrowed column cursor reading real cells from [`TestTable`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct TestCursor<'t> {
    /// Backing table.
    table: &'t TestTable,
    /// Zero-based column ordinal.
    column: ColumnNumber,
}

impl ColumnRead for TestCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.table.cell(row, self.column)
    }
    fn direct_slice(&self) -> ryo_table::table::types::DirectSlice<'_> {
        ryo_table::table::types::DirectSlice::Translated
    }
}

/// Borrowed table reader exposing real rows and columns of [`TestTable`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct TestReader<'t>(pub(crate) &'t TestTable);

impl StoredRead for TestReader<'_> {
    fn width(&self) -> Count {
        Count::from(self.0.kinds.len())
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.0.kind(column)
    }

    fn rows(&self) -> RowCount {
        self.0.rows()
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.0.cell(row, column)
    }
}

impl TableColumns for TestReader<'_> {
    type Cursor<'c>
        = TestCursor<'c>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        TestCursor {
            table: self.0,
            column,
        }
    }
}

impl TableRead for TestReader<'_> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
        for row_idx in 0_usize..self.0.rows.len() {
            if let Ok(raw) = u32::try_from(row_idx) {
                let row = RowNumber::from(raw);
                if self.0.cell(row, column) == key {
                    into.push(row);
                }
            }
        }
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let hits = self
            .0
            .index
            .get(col_idx)
            .and_then(|map| map.get(&u64::from(key)))
            .map_or(&[][..], Vec::as_slice);
        MatchedRows(hits)
    }

    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        mut hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        for row_idx in 0_usize..self.0.rows.len() {
            if let Ok(raw) = u32::try_from(row_idx) {
                let row = RowNumber::from(raw);
                if self.0.cell(row, column) == key && hit(row) == RowHit::Hit {
                    return RowHit::Hit;
                }
            }
        }
        RowHit::Miss
    }
}

/// Real in-memory writer/filler for [`Store`] recording rows, columns, and answer locations.
#[derive(Default)]
pub(crate) struct TestWriter {
    /// Declared column kinds for the table being built.
    pub kinds: Vec<CellKind>,
    /// Captured column buffers pushed via [`TableFill::column`] or [`TableWrite::column`].
    pub columns: Vec<Vec<CellWord>>,
    /// Captured row buffers pushed via [`TableWrite::row`] or [`AnswerWrite::answer`].
    pub rows: Vec<(Vec<CellWord>, u32, u32)>,
}

impl TestWriter {
    /// Converts accumulated rows or column buffers into a finished [`TestTable`].
    pub(crate) fn into_table(self) -> TestTable {
        if !self.rows.is_empty() || self.columns.is_empty() {
            return TestTable::from_rows(self.kinds, self.rows);
        }
        let row_count = self.columns.first().map_or(0_usize, Vec::len);
        let mut rows = Vec::with_capacity(row_count);
        for row_idx in 0_usize..row_count {
            let cells: Vec<CellWord> = self
                .columns
                .iter()
                .map(|col| {
                    col.get(row_idx)
                        .copied()
                        .unwrap_or(CellWord::from(u64::MAX))
                })
                .collect();
            rows.push((cells, 0_u32, 0_u32));
        }
        TestTable::from_rows(self.kinds, rows)
    }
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

    fn row(&mut self, cells: &[CellWord]) {
        self.rows.push((cells.to_vec(), 0_u32, 0_u32));
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }

    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        for &row in rows {
            let cells: Vec<CellWord> = columns.iter().map(|&col| from.cell(row, col)).collect();
            self.rows.push((cells, 0_u32, 0_u32));
        }
    }

    fn append(&mut self, from: &impl TableColumns) {
        let width = usize::from(from.width());
        let row_total = usize::from(from.rows());
        for row_idx in 0_usize..row_total {
            if let Ok(raw_row) = u32::try_from(row_idx) {
                let row = RowNumber::from(raw_row);
                let cells: Vec<CellWord> = (0_usize..width)
                    .filter_map(|col_idx| u32::try_from(col_idx).ok())
                    .map(|raw_col| from.cell(row, ColumnNumber::from(raw_col)))
                    .collect();
                self.rows.push((cells, 0_u32, 0_u32));
            }
        }
    }

    fn finish(self) -> Self::Table {
        self.into_table()
    }
}

impl AnswerWrite for TestWriter {
    type Table = TestTable;

    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.rows.push((
            words.into_vec(),
            u32::from(location.line),
            u32::from(location.column),
        ));
    }

    fn finish(self) -> Self::Table {
        self.into_table()
    }
}

/// Real in-memory `Tables` and `StoreFactory` double returning [`TestTable`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Store;

impl PackTables for Store {
    type Table = TestTable;
    type Packed = TestTable;

    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        TestReader(table)
    }

    fn pack(
        &mut self,
        table: &Self::Table,
        _origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        let spec: Vec<PackedColumn> = columns.into_iter().collect();
        if spec.len() != table.kinds.len() {
            return Err(TableError::WrongColumnCount {
                filled: Count::from(spec.len()),
                shape: Count::from(table.kinds.len()),
            });
        }
        let row_count = table.rows.len();
        for col in &spec {
            if let PackedColumn::Translated(values) = col
                && values.len() != row_count
            {
                return Err(TableError::UnequalColumnLengths);
            }
        }
        let mut rows = Vec::with_capacity(row_count);
        for row_idx in 0_usize..row_count {
            if let Ok(raw_row) = u32::try_from(row_idx) {
                let row = RowNumber::from(raw_row);
                let mut cells = Vec::with_capacity(spec.len());
                for (col_idx, col) in spec.iter().enumerate() {
                    let word = match col {
                        PackedColumn::Original => u32::try_from(col_idx)
                            .map_or(CellWord::from(u64::MAX), |num| {
                                table.cell(row, ColumnNumber::from(num))
                            }),
                        PackedColumn::Constant(value) => *value,
                        PackedColumn::Translated(values) => values
                            .get(row_idx)
                            .copied()
                            .unwrap_or(CellWord::from(u64::MAX)),
                    };
                    cells.push(word);
                }
                rows.push((cells, 0_u32, 0_u32));
            }
        }
        Ok(TestTable::from_rows(table.kinds.clone(), rows))
    }
}

impl StoreFactory for Store {
    type Store = Self;

    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self
    }
}
