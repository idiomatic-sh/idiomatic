//! Column-backed tables for exercising the real operator kernels at their port.
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    AnswerLocation, CellKind, CellWord, Count, DirectSlice, MatchedRows, RowCount, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use std::collections::HashMap;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, OnceLock};
mod factory;

/// Fail the fixture immediately when an infallible table-port operation asks for
/// a nonexistent row, column, identity or an exclusively retained allocation.
#[cfg(not(test))]
#[track_caller]
#[expect(
    clippy::expect_used,
    reason = "the infallible table port must fail a replay when its supplied fixture violates this invariant"
)]
fn required<T>(value: Option<T>, invariant: &str) -> T {
    value.expect(invariant)
}

/// Test targets use their ordinary assertion failure for an invalid fixture lookup.
#[cfg(test)]
#[track_caller]
fn required<T>(value: Option<T>, invariant: &str) -> T {
    value.expect(invariant)
}

/// Index a recorded coordinate in the host's address space.
fn address(value: u32) -> usize {
    required(
        usize::try_from(value).ok(),
        "recorded coordinate fits the host",
    )
}

/// The table port numbers each row and column with a 32-bit ordinal.
fn coordinate(value: usize) -> u32 {
    required(
        u32::try_from(value).ok(),
        "fixture exceeds addressable coordinates",
    )
}

/// Original row positions indexed by exact cell word.
type Postings = HashMap<CellWord, Vec<RowNumber>>;

/// Immutable column data whose clones preserve the original cells.
#[derive(Clone, PartialEq)]
pub(crate) struct TestTable(Arc<Contents>);
/// Immutable columns and per-column lazy indexes shared by readers.
#[derive(Debug)]
pub(crate) struct Contents {
    /// Declared order, names and kinds of the columns.
    shape: Shape,
    /// One value vector per column.
    columns: Vec<Vec<CellWord>>,
    /// Independent row count, including zero-width rows.
    rows: usize,
    /// Lazy equality postings for each column.
    indices: OnceLock<Vec<OnceLock<Postings>>>,
    /// Distinct keys cached in ascending word order by column.
    keys: OnceLock<Vec<OnceLock<Arc<[CellWord]>>>>,
}
// Compare the visible table, including column names and zero-width row counts.
// Warming an index does not alter the answer.
impl PartialEq for Contents {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape && self.rows == other.rows && self.columns == other.columns
    }
}
// Row-major literals describe numeric columns named by their zero-based position.
impl<const HEIGHT: usize, const WIDTH: usize> PartialEq<[[u64; WIDTH]; HEIGHT]> for TestTable {
    fn eq(&self, other: &[[u64; WIDTH]; HEIGHT]) -> bool {
        self.0.rows == HEIGHT
            && self.0.shape.as_ref().len() == WIDTH
            && self
                .0
                .shape
                .as_ref()
                .iter()
                .enumerate()
                .all(|(index, field)| {
                    let name = index.to_string();
                    field.kind == CellKind::Number && field.name.as_ref() == name.as_str()
                })
            && self.0.columns.len() == WIDTH
            && self.0.columns.iter().enumerate().all(|(index, column)| {
                column.len() == HEIGHT
                    && column
                        .iter()
                        .zip(other)
                        .all(|(&cell, row)| row.get(index).copied() == Some(u64::from(cell)))
            })
    }
}
impl AsRef<Arc<Contents>> for TestTable {
    fn as_ref(&self) -> &Arc<Contents> {
        &self.0
    }
}
/// Calls at the physical store boundary; addresses identify each retained source allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PortCall {
    /// Open the table at this address.
    Read(usize),
    /// Recycle a uniquely owned worker result at this storage address.
    Release(usize),
    /// Read one cell directly from the table at this address.
    Cell(usize),
    /// Bind a column at this storage address.
    Column(usize, ColumnNumber),
    /// Prepare one output shape in this worker.
    Prepare,
}
std::thread_local! {
    pub(crate) static PORTS: std::cell::RefCell<Option<Vec<PortCall>>> = const { std::cell::RefCell::new(None) };
}
/// The stock allocation and timing executables compile out the measurement branch.
fn observe<const COUNTED: bool>(call: PortCall) {
    if COUNTED {
        PORTS.with_borrow_mut(|log| {
            if let Some(log) = log {
                log.push(call);
            }
        });
    }
}
/// Move column buffers out of an unshared fixture without copying cell words.
impl TryFrom<TestTable> for Vec<Vec<CellWord>> {
    type Error = TestTable;
    fn try_from(table: TestTable) -> Result<Self, Self::Error> {
        Ok(Arc::try_unwrap(table.0).map_err(TestTable)?.columns)
    }
}
impl TestTable {
    /// Store the file's grammar vocabulary as one physical symbol column.
    pub(crate) fn vocabulary(words: impl IntoIterator<Item = CellWord>) -> Self {
        let shape = vec![ryo_table::table::types::ShapeColumn {
            name: String::from("word").into(),
            kind: CellKind::Symbol,
        }]
        .into();
        let mut writer = TestWriter::new(&shape);
        TableWrite::column(&mut writer, words.into_iter().collect());
        TableWrite::finish(writer)
    }
    /// Lend the grammar column as the file-input port requires.
    pub(crate) fn vocabulary_words(&self) -> &[CellWord] {
        self.0.columns.first().map_or(&[], Vec::as_slice)
    }
    /// The schema supplied when constructing this table.
    pub(crate) fn shape(&self) -> &Shape {
        &self.0.shape
    }
    /// Column names in their original physical order.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.shape().as_ref().iter().map(|col| col.name.as_ref())
    }
    /// Build a fixture from complete rows, retaining the zero-width row count.
    pub(crate) fn from_rows(shape: &Shape, rows: &[&[u64]]) -> Self {
        let mut writer = TestWriter::new(shape);
        for row in rows {
            TableWrite::row(
                &mut writer,
                &row.iter().copied().map(CellWord::from).collect::<Vec<_>>(),
            );
        }
        TableWrite::finish(writer)
    }
    /// Open a borrowed structural view.
    pub(crate) fn reader(&self) -> TestReader<'_> {
        TestReader(&self.0)
    }
    /// Capacity of the first payload column retained when an unshared table is recycled.
    pub(crate) fn first_column_capacity(&self) -> usize {
        self.0.columns.first().map_or(0, Vec::capacity)
    }
    /// Observe output in original row order.
    pub(crate) fn rows_as_words(&self) -> Vec<Vec<u64>> {
        (0..self.0.rows)
            .map(|row| {
                self.0
                    .columns
                    .iter()
                    .map(|column| u64::from(*required(column.get(row), "complete table column")))
                    .collect()
            })
            .collect()
    }
}
/// An independently borrowable column cursor.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TestCursor<'a, const DIRECT: bool = false>(&'a [CellWord]);
impl<const DIRECT: bool> AsRef<[CellWord]> for TestCursor<'_, DIRECT> {
    fn as_ref(&self) -> &[CellWord] {
        self.0
    }
}
impl<const DIRECT: bool> ColumnRead for TestCursor<'_, DIRECT> {
    fn at(&self, row: RowNumber) -> CellWord {
        *required(self.0.get(address(u32::from(row))), "requested fixture row")
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        if DIRECT {
            DirectSlice::Contiguous(self.0)
        } else {
            DirectSlice::Translated
        }
    }
}
/// Reader passed straight to real operators.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TestReader<'a, const COUNTED: bool = false, const DIRECT: bool = false>(
    &'a Contents,
);
impl<'a, const COUNTED: bool, const DIRECT: bool> TestReader<'a, COUNTED, DIRECT> {
    /// Each column has one lazy slot shared by all readers of this immutable table.
    pub(crate) fn postings(self) -> &'a [OnceLock<Postings>] {
        self.0.indices.get_or_init(|| {
            std::iter::repeat_with(OnceLock::new)
                .take(self.0.columns.len())
                .collect()
        })
    }
}
impl<const COUNTED: bool, const DIRECT: bool> StoredRead for TestReader<'_, COUNTED, DIRECT> {
    fn width(&self) -> Count {
        self.0.columns.len().into()
    }
    fn rows(&self) -> RowCount {
        self.0.rows.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        required(
            self.0.shape.as_ref().get(address(u32::from(column))),
            "requested fixture column",
        )
        .kind
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        observe::<COUNTED>(PortCall::Cell(std::ptr::from_ref(self.0).addr()));
        self.column(column).at(row)
    }
}
impl<const COUNTED: bool, const DIRECT: bool> TableColumns for TestReader<'_, COUNTED, DIRECT> {
    type Cursor<'c>
        = TestCursor<'c, DIRECT>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        observe::<COUNTED>(PortCall::Column(std::ptr::from_ref(self.0).addr(), column));
        TestCursor(required(
            self.0
                .columns
                .get(address(u32::from(column)))
                .map(Vec::as_slice),
            "requested fixture column",
        ))
    }
}
/// A real column sink; the stage under test must write each retained result.
#[derive(Debug)]
pub(crate) struct TestWriter {
    /// Exclusive table storage recovered from a completed operation.
    recycled: Option<Arc<Contents>>,
    /// Declared order, names and kinds of the columns.
    shape: Shape,
    /// One value vector per column.
    columns: Vec<Vec<CellWord>>,
    /// Independent row count, including zero-width rows.
    rows: usize,
    /// Position that receives the next filled column.
    next: usize,
}
impl TestWriter {
    /// Open an empty result with the declared shape.
    pub(crate) fn new(shape: &Shape) -> Self {
        Self {
            recycled: None,
            shape: shape.clone(),
            columns: std::iter::repeat_with(Vec::new)
                .take(shape.as_ref().len())
                .collect(),
            rows: 0,
            next: 0,
        }
    }
}
impl TableWrite for TestWriter {
    type Table = TestTable;
    fn row(&mut self, cells: &[CellWord]) {
        assert_eq!(
            self.columns.len(),
            cells.len(),
            "row width must match its declared shape"
        );
        for (column, word) in self.columns.iter_mut().zip(cells) {
            column.push(*word);
        }
        self.rows += 1;
    }
    fn column(&mut self, cells: ryo_table::table::types::CellColumn) {
        TableFill::column(self, cells);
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
        self.next = columns.len();
        for (slot, values) in self.columns.iter_mut().zip(columns) {
            slot.extend(values);
        }
        self.rows += usize::from(rows);
    }
    fn finish(self) -> Self::Table {
        assert!(
            self.columns.iter().all(|column| column.len() == self.rows),
            "every stored column must have the declared row count"
        );
        let contents = Contents {
            shape: self.shape,
            columns: self.columns,
            rows: self.rows,
            indices: OnceLock::new(),
            keys: OnceLock::new(),
        };
        if let Some(mut recycled) = self.recycled {
            *required(
                Arc::get_mut(&mut recycled),
                "worker owns its recycled table",
            ) = contents;
            TestTable(recycled)
        } else {
            TestTable(Arc::new(contents))
        }
    }
}
impl TableFill for TestWriter {
    fn take(&mut self) -> ryo_table::table::types::CellColumn {
        ryo_table::table::types::CellColumn::default()
    }
    fn column(&mut self, cells: ryo_table::table::types::CellColumn) {
        if self.next == 0 {
            self.rows = cells.len();
        }
        assert_eq!(self.rows, cells.len(), "filled columns must be rectangular");
        *required(
            self.columns.get_mut(self.next),
            "next column has a declared slot",
        ) = cells.0;
        self.next += 1;
    }
}

impl<const COUNTED: bool, const DIRECT: bool> TableRead for TestReader<'_, COUNTED, DIRECT> {
    fn matching(
        &self,
        column: ColumnNumber,
        key: CellWord,
        into: &mut ryo_table::table::types::RowBuffer,
    ) {
        into.clear();
        into.extend_from_slice(self.rows_of(column, key).0);
    }
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let ordinal = address(u32::from(column));
        let indices = self.postings();
        let index = required(indices.get(ordinal), "indexed fixture column").get_or_init(|| {
            index(required(
                self.0.columns.get(ordinal).map(Vec::as_slice),
                "indexed fixture column",
            ))
        });
        MatchedRows(index.get(&key).map_or(&[], Vec::as_slice))
    }
    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        self.rows_of(column, key).0.iter().copied()
    }
}
impl StoredRead for TestTable {
    fn width(&self) -> Count {
        self.reader().width()
    }
    fn rows(&self) -> RowCount {
        self.reader().rows()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.reader().kind(column)
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.reader().cell(row, column)
    }
}
impl AnswerWrite for TestWriter {
    type Table = TestTable;
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        let mut row = words.into_vec();
        row.push(u64::from(u32::from(location.line)).into());
        row.push(u64::from(u32::from(location.column)).into());
        TableWrite::row(self, &row);
    }
    fn finish(self) -> TestTable {
        TableWrite::finish(self)
    }
}
/// Column-backed store for actual operator timing, allocation and semantic checks.
#[derive(Default)]
pub(crate) struct Store<const COUNTED: bool = false, const DIRECT: bool = false> {
    /// Uniquely owned table buffers available for the next writer.
    free: Vec<Arc<Contents>>,
    /// Number of requests for the distinct key list.
    key_reads: AtomicUsize,
}
/// Build one column's equality postings in encounter order.
fn index(column: &[CellWord]) -> Postings {
    let mut postings = Postings::new();
    for (index, key) in column.iter().enumerate() {
        postings
            .entry(*key)
            .or_default()
            .push(coordinate(index).into());
    }
    postings
}
/// Distinct values owned by the table. An iterator clone shares all the storage.
#[derive(Clone)]
pub(crate) struct DistinctKeys {
    /// Immutable distinct words retained by the original table.
    values: Arc<[CellWord]>,
    /// Next value yielded to the caller.
    offset: usize,
}
impl<const COUNTED: bool, const DIRECT: bool> TablesServicePort for Store<COUNTED, DIRECT> {
    type Store = Self;
    fn packed<'a>(&self, packed: &'a TestTable) -> impl StoredRead + 'a + use<'a, COUNTED, DIRECT>
    where
        Self: 'a,
    {
        PackTablesServicePort::packed(self, packed)
    }

    fn worker(&self, _: WorkerShare) -> Self {
        Self::default()
    }
}
