//! Self-contained pooled `Tables` / `TableFill` mock for `ryo_language` tests and benchmarks.
use instrumentation::{Instruments, PointName};
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellColumn;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{
    AnswerLocation, CellKind, CellWord, Count, DirectSlice, MatchedRows, RowCount, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock, RwLockWriteGuard};

mod factory;

/// Stable store fill take point name observed by unit tests.
const POINT_FILL_TAKE: PointName = instrumentation::point_literal(b"store.fill.take");
/// Stable store fill column point name observed by unit tests.
const POINT_FILL_COLUMN: PointName = instrumentation::point_literal(b"store.fill.column");

/// Panics loudly with `message` when an unimplemented fake operation or broken invariant is hit.
pub(crate) fn fail_fake(message: &'static str) -> ! {
    panic!("{message}")
}

/// Locks `lock` or fails loudly if poisoned.
pub(crate) fn write_lock<'m, T>(
    lock: &'m RwLock<T>,
    label: &'static str,
) -> RwLockWriteGuard<'m, T> {
    match lock.write() {
        Ok(guard) => guard,
        Err(_) => fail_fake(label),
    }
}

/// Opens a single-worker pooled `Store` wired with `instruments`.
pub(crate) fn open_worker<I>(instruments: I) -> Store<I>
where
    I: Instruments,
{
    Store::new(instruments)
}

/// Original row positions indexed by exact cell word.
type Postings = HashMap<CellWord, Vec<RowNumber>>;

/// Prepared shape handle stored as an index into `Store::shapes` (`Copy`, zero-allocation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreparedShape(pub usize);

/// Immutable column storage shared by readers of a finished or filled table.
#[derive(Debug)]
pub(crate) struct Contents {
    /// Declared order, names, and kinds of the columns.
    shape: Arc<Shape>,
    /// One value vector per column.
    columns: Vec<Vec<CellWord>>,
    /// Logical row count.
    rows: usize,
    /// Lazy equality postings for each column.
    indices: OnceLock<Vec<OnceLock<Postings>>>,
}

/// Shared handle to a table stored in the local mock.
#[derive(Clone, Debug)]
pub(crate) struct TestTable(pub Arc<Contents>);

/// Borrowed column cursor (`Copy`, zero allocations).
#[derive(Clone, Copy)]
pub(crate) struct TestCursor<'a>(pub &'a [CellWord]);

impl ColumnRead for TestCursor<'_> {
    #[inline]
    fn at(&self, row: RowNumber) -> CellWord {
        let index = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        assert!(
            index < self.0.len(),
            "TestCursor::at row {index} out of bounds for column length {}",
            self.0.len(),
        );
        self.0
            .get(index)
            .copied()
            .unwrap_or_else(|| fail_fake("TestCursor::at row out of bounds"))
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

/// Borrowed table reader (`Copy`, zero allocations).
#[derive(Clone, Copy)]
pub(crate) struct TestReader<'a>(pub &'a Contents);

impl TestReader<'_> {
    /// Returns the lazy per-column postings slots for this table.
    fn postings(&self) -> &[OnceLock<Postings>] {
        self.0.indices.get_or_init(|| {
            let width = self.0.columns.len();
            let mut slots = Vec::with_capacity(width);
            slots.resize_with(width, OnceLock::new);
            slots
        })
    }
}

impl StoredRead for TestReader<'_> {
    fn width(&self) -> Count {
        Count::from(self.0.shape.as_ref().as_ref().len())
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let declared = self.0.shape.as_ref().as_ref();
        assert!(
            index < declared.len(),
            "TestReader::kind column {index} out of bounds for width {}",
            declared.len(),
        );
        declared.get(index).map_or_else(
            || fail_fake("TestReader::kind column out of bounds"),
            |col| col.kind,
        )
    }

    fn rows(&self) -> RowCount {
        RowCount::from(self.0.rows)
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
}

impl TableColumns for TestReader<'_> {
    type Cursor<'c>
        = TestCursor<'c>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        assert!(
            index < self.0.columns.len(),
            "TestReader::column {index} out of bounds for width {}",
            self.0.columns.len(),
        );
        TestCursor(self.0.columns.get(index).map_or_else(
            || fail_fake("TestReader::column out of bounds"),
            Vec::as_slice,
        ))
    }
}

impl TableRead for TestReader<'_> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut RowBuffer) {
        into.0.clear();
        into.0.extend_from_slice(self.rows_of(column, key).0);
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let ordinal = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        assert!(
            ordinal < self.0.columns.len(),
            "TestReader::rows_of column {ordinal} out of bounds for width {}",
            self.0.columns.len(),
        );
        let slot = self
            .postings()
            .get(ordinal)
            .unwrap_or_else(|| fail_fake("TestReader::rows_of postings slot missing"));
        let table = slot.get_or_init(|| {
            let slice = self.0.columns.get(ordinal).map_or_else(
                || fail_fake("TestReader::rows_of column missing"),
                Vec::as_slice,
            );
            let mut map = Postings::new();
            for (row_idx, &word) in slice.iter().enumerate() {
                let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                map.entry(word).or_default().push(row);
            }
            map
        });
        MatchedRows(table.get(&key).map_or(&[], Vec::as_slice))
    }

    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        self.rows_of(column, key).0.iter().copied()
    }
}

impl StoredRead for TestTable {
    fn width(&self) -> Count {
        TestReader(&self.0).width()
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        TestReader(&self.0).kind(column)
    }

    fn rows(&self) -> RowCount {
        TestReader(&self.0).rows()
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        TestReader(&self.0).cell(row, column)
    }
}

/// Distinct-key iterator over immutable sorted words.
#[derive(Clone)]
pub(crate) struct DistinctKeys {
    /// Immutable sorted distinct words.
    pub values: Arc<[CellWord]>,
    /// Next cursor offset.
    pub offset: usize,
}

impl Iterator for DistinctKeys {
    type Item = CellWord;

    fn next(&mut self) -> Option<Self::Item> {
        let word = self.values.get(self.offset).copied()?;
        self.offset = self.offset.saturating_add(1_usize);
        Some(word)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.values.len().saturating_sub(self.offset);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for DistinctKeys {}

/// Column-buffered writer and `TableFill` sink recycling buffers back to the worker pool on drop.
pub(crate) struct TestWriter<I: Instruments> {
    /// Prepared shape owned by this writer (resolved from `self.shapes` on publish).
    shape_id: usize,
    /// Declared column width of the shape.
    width: usize,
    /// Optional row-count capacity hint for `TableFill::take`.
    room: usize,
    /// Columns written so far.
    columns: Vec<Vec<CellWord>>,
    /// Recycled `Arc<Contents>` shell reused on `publish_table` or returned on `Drop`.
    recycled: Option<Arc<Contents>>,
    /// Logical row count written via `TableWrite::row` or `TableFill::column`.
    rows: usize,
    /// Shared shape registry for finishing without per-write `Shape` clones.
    shapes: Arc<RwLock<Vec<Arc<Shape>>>>,
    /// Worker-local O(1) pool of recycled table shells.
    pool: Arc<RwLock<Vec<Arc<Contents>>>>,
    /// Worker-local O(1) pool of cleared column value buffers stored inside one `Contents` carrier.
    buffers: Arc<RwLock<Contents>>,
    /// Measuring kit recording `store.fill.take` and `store.fill.column`.
    instruments: I,
}

impl<I: Instruments> Drop for TestWriter<I> {
    fn drop(&mut self) {
        if self.columns.capacity() == 0_usize && self.columns.is_empty() && self.recycled.is_none()
        {
            return;
        }
        let mut cols = std::mem::take(&mut self.columns);
        if !cols.is_empty() {
            let mut buffers = write_lock(&self.buffers, "TestWriter::drop buffers lock poisoned");
            for mut column in cols.drain(..) {
                if column.capacity() > 0_usize {
                    column.clear();
                    buffers.columns.push(column);
                }
            }
        }
        if let Some(mut handle) = self.recycled.take()
            && let Some(slot) = Arc::get_mut(&mut handle)
        {
            slot.columns = cols;
            slot.rows = 0_usize;
            write_lock(&self.pool, "TestWriter::drop pool lock poisoned").push(handle);
        } else if cols.capacity() > 0_usize {
            write_lock(&self.pool, "TestWriter::drop pool lock poisoned").push(Arc::new(
                Contents {
                    shape: self.shape(),
                    columns: cols,
                    rows: 0_usize,
                    indices: OnceLock::new(),
                },
            ));
        } else {
            // No shell and no retained column vector capacity to recycle.
        }
    }
}

impl<I: Instruments> TestWriter<I> {
    /// Returns the shared shape handle from the registry for `self.shape_id`.
    pub(crate) fn shape(&self) -> Arc<Shape> {
        let shapes = self
            .shapes
            .read()
            .unwrap_or_else(|_| fail_fake("TestWriter::shape registry lock poisoned"));
        assert!(
            self.shape_id < shapes.len(),
            "prepared shape {} not found in registry (len {})",
            self.shape_id,
            shapes.len(),
        );
        shapes
            .get(self.shape_id)
            .map_or_else(|| fail_fake("prepared shape missing"), Arc::clone)
    }

    /// Publishes `cols` and `rows` into a recycled or fresh `TestTable`.
    pub(crate) fn publish_table(&mut self, cols: Vec<Vec<CellWord>>, rows: usize) -> TestTable {
        let candidate = self.recycled.take().or_else(|| {
            write_lock(&self.pool, "TestWriter::publish_table pool lock poisoned").pop()
        });
        if let Some(mut handle) = candidate
            && let Some(slot) = Arc::get_mut(&mut handle)
        {
            slot.shape = self.shape();
            slot.columns = cols;
            slot.rows = rows;
            slot.indices = OnceLock::new();
            return TestTable(handle);
        }
        TestTable(Arc::new(Contents {
            shape: self.shape(),
            columns: cols,
            rows,
            indices: OnceLock::new(),
        }))
    }
}

impl<I: Instruments> TableFill for TestWriter<I> {
    fn take(&mut self) -> CellColumn {
        let start = self.instruments.enter(POINT_FILL_TAKE);
        let mut buf = write_lock(&self.buffers, "TableFill::take buffers lock poisoned")
            .columns
            .pop()
            .unwrap_or_default();
        buf.clear();
        if self.room > buf.capacity() {
            buf.reserve(self.room);
        }
        self.instruments.leave(start, &[]);
        CellColumn(buf)
    }

    fn column(&mut self, cells: CellColumn) {
        let start = self.instruments.enter(POINT_FILL_COLUMN);
        if self.columns.is_empty() {
            self.rows = cells.0.len();
        }
        self.columns.push(cells.0);
        self.instruments.leave(start, &[]);
    }
}

impl<I: Instruments> TableWrite for TestWriter<I> {
    type Table = TestTable;

    fn row(&mut self, cells: &[CellWord]) {
        assert_eq!(
            cells.len(),
            self.width,
            "TestWriter::row width {} does not match shape width {}",
            cells.len(),
            self.width,
        );
        if self.columns.is_empty() {
            for _ in 0..self.width {
                let buf = self.take();
                self.columns.push(buf.0);
            }
        }
        for (col, &word) in self.columns.iter_mut().zip(cells.iter()) {
            col.push(word);
        }
        self.rows = self.rows.saturating_add(1_usize);
    }

    fn column(&mut self, cells: CellColumn) {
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
        assert_eq!(columns.len(), self.width, "writer width differs");
        if self.columns.is_empty() {
            for _ in 0..self.width {
                let buf = self.take();
                self.columns.push(buf.0);
            }
        }
        for (dst, source) in self.columns.iter_mut().zip(columns) {
            dst.extend(source);
            assert_eq!(dst.len(), self.rows + usize::from(rows), "uneven column");
        }
        self.rows = self.rows.saturating_add(usize::from(rows));
    }
    fn finish(mut self) -> Self::Table {
        let mut cols = std::mem::take(&mut self.columns);
        if cols.is_empty() {
            cols.resize_with(self.width, Vec::new);
        }
        assert_eq!(
            cols.len(),
            self.width,
            "TestWriter::finish column count {} does not match shape width {}",
            cols.len(),
            self.width,
        );
        let rows = cols.first().map_or(0_usize, Vec::len);
        assert!(
            cols.iter().all(|column| column.len() == rows),
            "TestWriter::finish encountered unequal column lengths",
        );
        self.publish_table(cols, rows)
    }
}

impl<I: Instruments> AnswerWrite for TestWriter<I> {
    type Table = TestTable;

    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        let mut row = words.into_vec();
        row.push(CellWord::from(u64::from(u32::from(location.line))));
        row.push(CellWord::from(u64::from(u32::from(location.column))));
        TableWrite::row(self, &row);
    }

    fn finish(self) -> TestTable {
        TableWrite::finish(self)
    }
}

/// Creates an empty `Contents` carrier backing the O(1) cleared-buffer stack.
fn empty_buffer_carrier() -> Contents {
    Contents {
        shape: Arc::new(Shape::from(Vec::new())),
        columns: Vec::new(),
        rows: 0_usize,
        indices: OnceLock::new(),
    }
}

/// Worker-local pooled mock `Tables` store parameterized by `I: Instruments`.
pub(crate) struct Store<I: Instruments> {
    /// Shared prepared shapes indexed by `PreparedShape` across factory and workers.
    pub shapes: Arc<RwLock<Vec<Arc<Shape>>>>,
    /// Worker-local O(1) pool of recycled table shells.
    pub pool: Arc<RwLock<Vec<Arc<Contents>>>>,
    /// Worker-local O(1) pool of cleared column value buffers stored inside one `Contents` carrier.
    pub buffers: Arc<RwLock<Contents>>,
    /// Measuring kit forwarded to `TestWriter` for `store.fill.*` observations.
    pub instruments: I,
}

impl<I: Instruments> Store<I> {
    /// Creates a new pooled mock worker store wired with `instruments`.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            shapes: Arc::new(RwLock::new(Vec::new())),
            pool: Arc::new(RwLock::new(Vec::new())),
            buffers: Arc::new(RwLock::new(empty_buffer_carrier())),
            instruments,
        }
    }

    /// Opens a `TestWriter` for `shape` with an optional row-capacity `room`.
    pub(crate) fn open_writer(&self, shape: PreparedShape, room: usize) -> TestWriter<I> {
        let width = {
            let shapes = self
                .shapes
                .read()
                .unwrap_or_else(|_| fail_fake("Store::open_writer shape lock poisoned"));
            assert!(
                shape.0 < shapes.len(),
                "prepared shape {} not found in registry (len {})",
                shape.0,
                shapes.len(),
            );
            shapes.get(shape.0).map_or_else(
                || fail_fake("prepared shape missing"),
                |entry| entry.as_ref().as_ref().len(),
            )
        };
        let mut recycled = write_lock(&self.pool, "Store::open_writer pool lock poisoned").pop();
        let mut cols = if let Some(handle) = recycled.as_mut()
            && let Some(slot) = Arc::get_mut(handle)
        {
            std::mem::take(&mut slot.columns)
        } else {
            Vec::new()
        };
        cols.clear();
        if width > cols.capacity() {
            cols.reserve(width);
        }
        TestWriter {
            shape_id: shape.0,
            width,
            room,
            columns: cols,
            recycled,
            rows: 0_usize,
            shapes: Arc::clone(&self.shapes),
            pool: Arc::clone(&self.pool),
            buffers: Arc::clone(&self.buffers),
            instruments: self.instruments.clone(),
        }
    }
}

impl<I: Instruments> StoreFactory for Store<I> {
    type Store = Self;

    fn packed<'a>(&self, packed: &'a TestTable) -> impl StoredRead + 'a + use<'a, I>
    where
        Self: 'a,
    {
        PackTablesServicePort::packed(self, packed)
    }

    fn worker(&self, _share: WorkerShare) -> Self {
        Self {
            shapes: Arc::clone(&self.shapes),
            pool: Arc::new(RwLock::new(Vec::new())),
            buffers: Arc::new(RwLock::new(empty_buffer_carrier())),
            instruments: self.instruments.clone(),
        }
    }
}
