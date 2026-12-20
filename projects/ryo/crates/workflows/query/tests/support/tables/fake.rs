//! Shared fake `Tables` / `StoreFactory` / `TableFill` double for unit tests, integration tests, and replays.
//!
//! Paired with `tests/support/tables/factory.rs` under `test-table-stores`.
use rustc_hash::FxHashMap;
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    AnswerLocation, CellColumn, CellKind, CellWord, Count, DirectSlice, MatchedRows, PackedColumn,
    RowBuffer, RowCount, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;

mod factory;

/// Real in-memory stored rows backing test `Scan` and `CrossFileServicePort` tables.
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
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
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
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut RowBuffer) {
        into.0.clear();
        for row_idx in 0_usize..self.0.rows.len() {
            if let Ok(raw) = u32::try_from(row_idx) {
                let row = RowNumber::from(raw);
                if self.0.cell(row, column) == key {
                    into.0.push(row);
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

    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        self.rows_of(column, key).0.iter().copied()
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
    fn take(&mut self) -> CellColumn {
        CellColumn(Vec::new())
    }

    fn column(&mut self, cells: CellColumn) {
        self.columns.push(cells.0);
    }
}

impl TableWrite for TestWriter {
    type Table = TestTable;

    fn row(&mut self, cells: &[CellWord]) {
        self.rows.push((cells.to_vec(), 0_u32, 0_u32));
    }

    fn column(&mut self, cells: CellColumn) {
        self.columns.push(cells.0);
    }

    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        self.append(columns, rows);
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        let mut columns: Vec<_> = columns.collect();
        for _ in 0..usize::from(rows) {
            self.rows.push((
                columns.iter_mut().filter_map(Iterator::next).collect(),
                0,
                0,
            ));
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

    fn packed<'a>(&self, packed: &'a TestTable) -> impl StoredRead + 'a + use<'a>
    where
        Self: 'a,
    {
        TestReader(packed)
    }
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

    fn packed<'a>(&self, packed: &'a TestTable) -> impl StoredRead + 'a + use<'a>
    where
        Self: 'a,
    {
        TestReader(packed)
    }
    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self
    }
}
