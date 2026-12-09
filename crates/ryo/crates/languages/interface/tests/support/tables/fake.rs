//! Self-contained pooled `Tables` / `TableFill` mock for `ryo_language` tests and benchmarks.

mod builder;

use instrumentation::{Instruments, PointName, point_literal};
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_table::table::service::columns;
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count, MatchedRows,
    RowCount, RowHit, RowNumber, Shape, ShapeColumn, StoreFactory, StoredRead, TableColumns,
    TableFill, TableRead, TableWrite, WorkerShare,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Stable store fill take point name observed by unit tests.
const POINT_FILL_TAKE: PointName = point_literal(b"store.fill.take");
/// Stable store fill column point name observed by unit tests.
const POINT_FILL_COLUMN: PointName = point_literal(b"store.fill.column");

/// Builds a `Shape` matching every declared column of catalog `relation`.
pub(crate) fn catalog_shape(relation: Relation) -> Shape {
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}

/// Opens a single-worker pooled `Store` wired with `instruments`.
pub(crate) fn open_worker<I>(instruments: I) -> Store<I>
where
    I: Instruments,
{
    Store::new(instruments)
}

/// Original row positions indexed by exact cell word.
pub(crate) type Postings = HashMap<CellWord, Vec<RowNumber>>;

/// Prepared shape handle stored as an index into `Store::shapes` (`Copy`, zero-allocation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreparedShape(pub usize);

/// Shared recycled buffer pool owned by one worker `Store` and its active writers.
#[derive(Default)]
pub(crate) struct ColumnPool {
    /// Cleared column cell buffers reused across fills with zero reallocation.
    pub spares: Vec<Vec<CellWord>>,
    /// Cleared outer column-list containers reused across writers.
    pub vec_pool: Vec<Vec<Vec<CellWord>>>,
    /// Uniquely owned table allocations recycled on `release`.
    pub table_pool: Vec<Arc<Contents>>,
}

impl ColumnPool {
    /// Recycles `cols` and every inner column vector into this pool while preserving capacity.
    pub(crate) fn recycle_columns(&mut self, mut cols: Vec<Vec<CellWord>>) {
        for mut column in cols.drain(..) {
            column.clear();
            self.spares.push(column);
        }
        self.vec_pool.push(cols);
    }
}

/// Immutable column storage shared by readers of a finished or filled table.
#[derive(Debug)]
pub(crate) struct Contents {
    /// Declared order, names, and kinds of the columns.
    pub shape: Arc<Shape>,
    /// One value vector per column.
    pub columns: Vec<Vec<CellWord>>,
    /// Logical row count.
    pub rows: usize,
    /// Lazy equality postings for each column.
    pub indices: OnceLock<Vec<OnceLock<Postings>>>,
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
        self.0
            .get(index)
            .copied()
            .unwrap_or_else(|| CellWord::from(0_u64))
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
        Count::from(columns(&self.0.shape).len())
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        columns(&self.0.shape)
            .get(index)
            .map_or(CellKind::Number, |col| col.kind)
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
        TestCursor(self.0.columns.get(index).map_or(&[], Vec::as_slice))
    }
}

impl TableRead for TestReader<'_> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
        into.extend_from_slice(self.rows_of(column, key).0);
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let ordinal = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some(slot) = self.postings().get(ordinal) else {
            return MatchedRows(&[]);
        };
        let table = slot.get_or_init(|| {
            let slice = self.0.columns.get(ordinal).map_or(&[][..], Vec::as_slice);
            let mut map = Postings::new();
            for (row_idx, &word) in slice.iter().enumerate() {
                let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                map.entry(word).or_default().push(row);
            }
            map
        });
        MatchedRows(table.get(&key).map_or(&[], Vec::as_slice))
    }

    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        mut hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        if self
            .rows_of(column, key)
            .0
            .iter()
            .any(|&row| hit(row) == RowHit::Hit)
        {
            RowHit::Hit
        } else {
            RowHit::Miss
        }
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

/// Column-buffered writer and `TableFill` sink recycling buffers back to `ColumnPool` on drop.
pub(crate) struct TestWriter<I: Instruments> {
    /// Prepared shape owned by this writer (cloned only on `finish` / `filled` if no recycled table exists).
    pub shape_id: usize,
    /// Declared column width of the shape.
    pub width: usize,
    /// Optional row-count capacity hint for `TableFill::take`.
    pub room: usize,
    /// Columns written so far.
    pub columns: Vec<Vec<CellWord>>,
    /// Logical row count written via `TableWrite::row` or `TableFill::column`.
    pub rows: usize,
    /// Shared shape registry for finishing without per-write `Shape` clones.
    pub shapes: Arc<Mutex<Vec<Arc<Shape>>>>,
    /// Shared buffer pool returning spares on `Drop`.
    pub pool: Arc<Mutex<ColumnPool>>,
    /// Measuring kit recording `store.fill.take` and `store.fill.column`.
    pub instruments: I,
}

impl<I: Instruments> Drop for TestWriter<I> {
    fn drop(&mut self) {
        if self.columns.capacity() == 0_usize && self.columns.is_empty() {
            return;
        }
        let cols = std::mem::take(&mut self.columns);
        if let Ok(mut pool) = self.pool.lock() {
            pool.recycle_columns(cols);
        }
    }
}

impl<I: Instruments> TestWriter<I> {
    /// Returns the shared shape handle from the registry for `self.shape_id`.
    pub(crate) fn shape(&self) -> Arc<Shape> {
        if let Ok(shapes) = self.shapes.lock()
            && let Some(shape) = shapes.get(self.shape_id)
        {
            return Arc::clone(shape);
        }
        Arc::new(Shape::from(Vec::new()))
    }

    /// Publishes `cols` and `rows` into a recycled or fresh `TestTable`.
    pub(crate) fn publish_table(&mut self, cols: Vec<Vec<CellWord>>, rows: usize) -> TestTable {
        if let Ok(mut pool) = self.pool.lock()
            && let Some(mut handle) = pool.table_pool.pop()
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
    fn take(&mut self) -> Vec<CellWord> {
        let start = self.instruments.enter(POINT_FILL_TAKE);
        let mut buf = self
            .pool
            .lock()
            .ok()
            .and_then(|mut pool| pool.spares.pop())
            .unwrap_or_default();
        buf.clear();
        if self.room > buf.capacity() {
            buf.reserve(self.room);
        }
        self.instruments.leave(start, &[]);
        buf
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let start = self.instruments.enter(POINT_FILL_COLUMN);
        if self.columns.is_empty() {
            self.rows = cells.len();
        }
        self.columns.push(cells);
        self.instruments.leave(start, &[]);
    }
}

impl<I: Instruments> TableWrite for TestWriter<I> {
    type Table = TestTable;

    fn row(&mut self, cells: &[CellWord]) {
        if self.columns.is_empty() {
            for _ in 0..self.width {
                let buf = self.take();
                self.columns.push(buf);
            }
        }
        for (col, &word) in self.columns.iter_mut().zip(cells.iter()) {
            col.push(word);
        }
        self.rows = self.rows.saturating_add(1_usize);
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        TableFill::column(self, cells);
    }

    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        if self.columns.is_empty() {
            for _ in 0..columns.len() {
                let buf = self.take();
                self.columns.push(buf);
            }
        }
        for (dst, &col) in self.columns.iter_mut().zip(columns.iter()) {
            let cursor = from.column(col);
            dst.extend(rows.iter().map(|&row| cursor.at(row)));
        }
        self.rows = self.rows.saturating_add(rows.len());
    }

    fn append(&mut self, from: &impl TableColumns) {
        let width = usize::from(from.width());
        let rows = usize::from(from.rows());
        if self.columns.is_empty() {
            for _ in 0..width {
                let buf = self.take();
                self.columns.push(buf);
            }
        }
        for (col_idx, dst) in self.columns.iter_mut().take(width).enumerate() {
            let col = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            let cursor = from.column(col);
            dst.extend((0..rows).map(|row_idx| {
                cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX)))
            }));
        }
        self.rows = self.rows.saturating_add(rows);
    }

    fn finish(mut self) -> Self::Table {
        let mut cols = std::mem::take(&mut self.columns);
        if cols.is_empty() {
            cols.resize_with(self.width, Vec::new);
        }
        let rows = cols.first().map_or(0_usize, Vec::len);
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

/// Worker-local pooled mock `Tables` store parameterized by `I: Instruments`.
pub(crate) struct Store<I: Instruments> {
    /// Prepared shapes indexed by `PreparedShape`.
    pub shapes: Arc<Mutex<Vec<Arc<Shape>>>>,
    /// Shared column and table recycle pool.
    pub pool: Arc<Mutex<ColumnPool>>,
    /// Measuring kit forwarded to `TestWriter` for `store.fill.*` observations.
    pub instruments: I,
}

impl<I: Instruments> Store<I> {
    /// Creates a new pooled mock worker store wired with `instruments`.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            shapes: Arc::new(Mutex::new(Vec::new())),
            pool: Arc::new(Mutex::new(ColumnPool::default())),
            instruments,
        }
    }

    /// Opens a `TestWriter` for `shape` with an optional row-capacity `room`.
    pub(crate) fn open_writer(&self, shape: PreparedShape, room: usize) -> TestWriter<I> {
        let width = self
            .shapes
            .lock()
            .ok()
            .and_then(|shapes| shapes.get(shape.0).map(|entry| columns(entry).len()))
            .unwrap_or(0_usize);
        let mut cols = self
            .pool
            .lock()
            .ok()
            .and_then(|mut pool| pool.vec_pool.pop())
            .unwrap_or_default();
        cols.clear();
        if width > cols.capacity() {
            cols.reserve(width);
        }
        TestWriter {
            shape_id: shape.0,
            width,
            room,
            columns: cols,
            rows: 0_usize,
            shapes: Arc::clone(&self.shapes),
            pool: Arc::clone(&self.pool),
            instruments: self.instruments.clone(),
        }
    }
}

impl<I: Instruments> StoreFactory for Store<I> {
    type Store = Self;

    fn worker(&self, _share: WorkerShare) -> Self {
        Self::new(self.instruments.clone())
    }
}
