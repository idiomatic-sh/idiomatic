//! `WriterService`, `TableWrite`, `TableFill`, and validated-fill construction for `WorkerWriter` and `WorkerFiller`.

use super::types::{
    FillerBuffers, FillerParts, ValidatedFill, ValidatedFillStorage, WorkerFiller,
    WorkerFillerStorage, WorkerWriter, WorkerWriterStorage, WriteState,
};
use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::prepared_shape::service::{return_spare, take_spare};
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_column::service::new_cache;
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTable};
use crate::tables::constants::{OK, REFUSED};
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::table::service::columns;
use ryo_table::{
    CellWord, ColumnNumber, ColumnRead as _, Count, RowCount, RowNumber, Shape, StoredRead,
    TableColumns, TableError, TableFill, TableWrite,
};
use std::cell::{OnceCell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

impl<P: ColumnPool, I> WorkerWriter<P, I> {
    /// Constructs an open `WorkerWriter` over `columns`.
    #[must_use = "discarding the writer drops its acquired columns"]
    pub(crate) fn from_parts(
        shape: Shape,
        columns: Vec<Vec<CellWord>>,
        room_hint: RowCount,
        pool: P,
        instruments: I,
        tables: TableService<P, I>,
    ) -> Self {
        let pre_acquired = Count::from(columns.len());
        Self::from(WorkerWriterStorage {
            shape,
            columns,
            pre_acquired,
            next_take: Count::from(0),
            room_hint,
            filled_columns: Count::from(0),
            rows: RowCount::from(0),
            pool,
            instruments,
            tables,
            state: WriteState::Open,
        })
    }

    /// Borrows the writer's shape.
    pub(crate) fn shape(&self) -> &Shape {
        &self.as_ref().shape
    }

    /// Borrows the writer's mutable column buffers.
    pub(crate) fn columns_mut(&mut self) -> &mut Vec<Vec<CellWord>> {
        &mut self.as_mut().columns
    }

    /// Returns how many columns were pre-acquired at open time.
    pub(crate) fn pre_acquired(&self) -> Count {
        self.as_ref().pre_acquired
    }

    /// Returns the next column index eligible for `TableFill::take`.
    pub(crate) fn next_take(&self) -> Count {
        self.as_ref().next_take
    }

    /// Updates the next column index eligible for `TableFill::take`.
    pub(crate) fn set_next_take(&mut self, index: Count) {
        self.as_mut().next_take = index;
    }

    /// Returns the row-room hint supplied when this writer was opened.
    pub(crate) fn room_hint(&self) -> RowCount {
        self.as_ref().room_hint
    }

    /// Returns how many columns have been populated so far.
    pub(crate) fn filled_columns(&self) -> Count {
        self.as_ref().filled_columns
    }

    /// Updates how many columns have been populated so far.
    pub(crate) fn set_filled_columns(&mut self, count: Count) {
        self.as_mut().filled_columns = count;
    }

    /// Returns how many rows have been written so far.
    pub(crate) fn rows(&self) -> RowCount {
        self.as_ref().rows
    }

    /// Updates how many rows have been written so far.
    pub(crate) fn set_rows(&mut self, rows: RowCount) {
        self.as_mut().rows = rows;
    }

    /// Borrows the column pool.
    pub(crate) fn pool(&self) -> &P {
        &self.as_ref().pool
    }

    /// Borrows the measuring adapter.
    pub(crate) fn instruments(&self) -> &I {
        &self.as_ref().instruments
    }

    /// Borrows the table factory.
    pub(crate) fn tables(&self) -> &TableService<P, I> {
        &self.as_ref().tables
    }

    /// Marks the writer finished so `Drop` will not return its columns to the pool.
    pub(crate) fn mark_finished(&mut self) {
        self.as_mut().state = WriteState::Finished;
    }
}

impl<P, I> WorkerFiller<P, I> {
    /// Creates a `WorkerFiller` backed by `spare` and its popped `available` columns.
    #[must_use = "discarding the filler drops its reusable fill spare"]
    pub(crate) fn from_parts(
        shape: Shape,
        spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
        available: Vec<Vec<CellWord>>,
        width: Count,
        instruments: I,
    ) -> Self {
        Self::from(WorkerFillerStorage {
            shape,
            buffers: FillerBuffers {
                spare,
                available,
                submitted: Vec::with_capacity(usize::from(width)),
            },
            instruments,
            _pool: PhantomData,
        })
    }

    /// Pops one reusable cleared column vector from the fill spare.
    pub(crate) fn pop_available(&mut self) -> Vec<CellWord> {
        let mut buffer = self.as_mut().buffers.available.pop().unwrap_or_default();
        buffer.clear();
        buffer
    }

    /// Appends a completed column vector to the submitted fill.
    pub(crate) fn push_submitted(&mut self, cells: Vec<CellWord>) {
        self.as_mut().buffers.submitted.push(cells);
    }

    /// Borrows the measuring adapter.
    pub(crate) fn instruments(&self) -> &I {
        &self.as_ref().instruments
    }

    /// Consumes the filler into its shape, spare cell, and submitted columns, returning unused spares.
    pub(crate) fn into_parts(self) -> FillerParts {
        let mut storage = WorkerFillerStorage::from(self);
        let mut unused = core::mem::take(&mut storage.buffers.available);
        if !unused.is_empty() {
            unused.reverse();
            return_spare(&storage.buffers.spare, unused);
        }
        FillerParts {
            shape: storage.shape,
            spare: Rc::clone(&storage.buffers.spare),
            submitted: core::mem::take(&mut storage.buffers.submitted),
        }
    }
}

impl<P: ColumnPool, I> ValidatedFill<P, I> {
    /// Wraps a validated `FilledInner` together with its worker table service.
    #[must_use = "discarding the validated fill drops its filled columns"]
    pub(crate) fn from_parts(inner: Rc<FilledInner>, tables: TableService<P, I>) -> Self {
        Self::from(ValidatedFillStorage { inner, tables })
    }

    /// Borrows the shared `FilledInner`.
    pub(crate) fn inner(&self) -> &Rc<FilledInner> {
        &self.as_ref().inner
    }

    /// Borrows the worker table factory.
    pub(crate) fn tables(&self) -> &TableService<P, I> {
        &self.as_ref().tables
    }
}

/// Opens pooled, prefix, retained, and filled writers and validates completed language fills.
#[derive(Debug)]
pub(crate) struct WriterService<P, I> {
    /// Column pool acquiring writer column buffers.
    pool: P,
    /// Measuring adapter recording fill validation and writer operations.
    instruments: I,
    /// Index service allocating lazy column indexes for validated fills.
    indexes: IndexService<I>,
    /// Table factory passed into opened writers and validated fills.
    tables: TableService<P, I>,
}

impl<P, I> WriterService<P, I> {
    /// Constructs a writer service from its worker pool, instruments, index, and table services.
    #[must_use = "discarding the writer service drops its worker handles"]
    pub(crate) const fn new(
        pool: P,
        instruments: I,
        indexes: IndexService<I>,
        tables: TableService<P, I>,
    ) -> Self {
        Self {
            pool,
            instruments,
            indexes,
            tables,
        }
    }

    /// Opens a pooled `WorkerWriter` for the full width of `prepared`.
    #[must_use = "discarding the writer drops its acquired columns"]
    pub(crate) fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>
    where
        P: ColumnPool,
        I: Instruments,
    {
        let width = Count::from(columns(prepared.shape()).len());
        let mut cols = self.pool.list(width);
        if usize::from(width) > 0 {
            self.pool.take(room, width, &mut cols);
        }
        WorkerWriter::from_parts(
            prepared.shape().clone(),
            cols.into_vec(),
            room,
            self.pool.clone(),
            self.instruments.clone(),
            self.tables.clone(),
        )
    }

    /// Opens a pooled `WorkerWriter` acquiring only `source.width()` columns so computed tails adopt cleanly.
    #[must_use = "discarding the writer drops its acquired prefix columns"]
    pub(crate) fn open_prefix(
        &self,
        prepared: &PreparedShape,
        source: &impl StoredRead,
    ) -> WorkerWriter<P, I>
    where
        P: ColumnPool,
        I: Instruments,
    {
        let total_width = Count::from(columns(prepared.shape()).len());
        let prefix_width = source.width();
        let mut cols = self.pool.list(total_width);
        let source_rows = source.rows();
        if usize::from(prefix_width) > 0 {
            self.pool.take(source_rows, prefix_width, &mut cols);
        }
        WorkerWriter::from_parts(
            prepared.shape().clone(),
            cols.into_vec(),
            source_rows,
            self.pool.clone(),
            self.instruments.clone(),
            self.tables.clone(),
        )
    }

    /// Opens a retained `WorkerWriter` allocating exact `room` capacity without touching the column pool.
    #[must_use = "discarding the writer drops its retained buffers"]
    pub(crate) fn open_retained(
        &self,
        prepared: &PreparedShape,
        room: RowCount,
    ) -> WorkerWriter<P, I>
    where
        P: ColumnPool,
        I: Instruments,
    {
        let width = columns(prepared.shape()).len();
        let rows = usize::from(room);
        let cols = core::iter::repeat_with(|| Vec::with_capacity(rows))
            .take(width)
            .collect();
        WorkerWriter::from_parts(
            prepared.shape().clone(),
            cols,
            room,
            self.pool.clone(),
            self.instruments.clone(),
            self.tables.clone(),
        )
    }

    /// Opens a `WorkerFiller` over `prepared`'s per-shape fill spare.
    #[must_use = "discarding the filler drops its spare columns"]
    pub(crate) fn open_filler(&self, prepared: &PreparedShape) -> WorkerFiller<P, I>
    where
        P: ColumnPool,
        I: Instruments,
    {
        let width = Count::from(columns(prepared.shape()).len());
        let mut available = take_spare(prepared, width);
        available.reverse();
        WorkerFiller::from_parts(
            prepared.shape().clone(),
            Rc::clone(prepared.spare()),
            available,
            width,
            self.instruments.clone(),
        )
    }

    /// Validates a submitted `WorkerFiller`, returning `ValidatedFill` or dropping malformed columns.
    ///
    /// # Errors
    ///
    /// Returns `TableError::WrongColumnCount` if the first column has rows and the column count
    /// disagrees with `shape`, or `TableError::UnequalColumnLengths` if any column length differs.
    pub(crate) fn validate_fill(
        &self,
        fill: WorkerFiller<P, I>,
    ) -> Result<ValidatedFill<P, I>, TableError>
    where
        P: ColumnPool,
        I: Instruments,
    {
        let start = self.instruments.enter(StorePoint::TablesFilled.into());
        let FillerParts {
            shape,
            spare,
            mut submitted,
        } = fill.into_parts();
        let expected_width = columns(&shape).len();
        let submitted_width = submitted.len();
        let rows = submitted.first().map_or(0, Vec::len);

        if rows > 0 && submitted_width != expected_width {
            self.instruments
                .outcome(StorePoint::TablesFilled.into(), REFUSED);
            self.tables
                .rooms()
                .leave_rows(start, RowCount::from(rows), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(submitted_width),
                shape: Count::from(expected_width),
            });
        }

        if submitted.iter().any(|column| column.len() != rows) {
            self.instruments
                .outcome(StorePoint::TablesFilled.into(), REFUSED);
            self.tables
                .rooms()
                .leave_rows(start, RowCount::from(rows), RowCount::from(0));
            return Err(TableError::UnequalColumnLengths);
        }

        if submitted.len() < expected_width {
            submitted.resize_with(expected_width, Vec::new);
        }

        let row_count = RowCount::from(rows);
        let width = Count::from(expected_width);
        self.instruments
            .outcome(StorePoint::TablesFilled.into(), OK);
        self.tables.rooms().leave_rows(start, row_count, row_count);

        Ok(ValidatedFill::from_parts(
            Rc::new(FilledInner {
                shape,
                rows: row_count,
                columns: submitted,
                word_map: OnceCell::new(),
                cache: new_cache(width),
                indexes: self.indexes.new_kept(width),
                spare,
            }),
            self.tables.clone(),
        ))
    }
}

impl<P: ColumnPool, I: Instruments> TableWrite for WorkerWriter<P, I> {
    type Table = WorkerTable<P, I>;

    fn row(&mut self, cells: &[CellWord]) {
        let width = columns(self.shape()).len();
        if self.columns_mut().len() < width {
            self.columns_mut().resize_with(width, Vec::new);
        }
        for (dst, &cell) in self.columns_mut().iter_mut().zip(cells.iter()) {
            dst.push(cell);
        }
        self.set_filled_columns(Count::from(width));
        self.set_rows(RowCount::from(usize::from(self.rows()).saturating_add(1)));
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let len = RowCount::from(cells.len());
        let start = self.instruments().enter(StorePoint::WriterColumn.into());
        install_writer_column(self, cells);
        self.tables().rooms().leave_rows(start, len, len);
    }

    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        let start = self.instruments().enter(StorePoint::WriterGather.into());
        if self.columns_mut().len() < columns.len() {
            self.columns_mut().resize_with(columns.len(), Vec::new);
        }
        for (dst, &src_col) in self.columns_mut().iter_mut().zip(columns.iter()) {
            let cursor = from.column(src_col);
            dst.reserve(rows.len());
            for &row in rows {
                dst.push(cursor.at(row));
            }
        }
        let next_filled = usize::from(self.filled_columns()).max(columns.len());
        self.set_filled_columns(Count::from(next_filled));
        let added = RowCount::from(rows.len());
        self.set_rows(RowCount::from(
            usize::from(self.rows()).saturating_add(rows.len()),
        ));
        self.tables().rooms().leave_rows(start, added, added);
    }

    fn append(&mut self, from: &impl TableColumns) {
        let source_rows = from.rows();
        let row_len = usize::from(source_rows);
        let source_width = usize::from(from.width());
        let start = self.instruments().enter(StorePoint::WriterAppend.into());
        if self.columns_mut().len() < source_width {
            self.columns_mut().resize_with(source_width, Vec::new);
        }
        for col_idx in 0..source_width {
            if let Ok(ordinal) = u32::try_from(col_idx)
                && let Some(dst) = self.columns_mut().get_mut(col_idx)
            {
                let cursor = from.column(ColumnNumber::from(ordinal));
                dst.reserve(row_len);
                for row_idx in 0..row_len {
                    if let Ok(row_ord) = u32::try_from(row_idx) {
                        dst.push(cursor.at(RowNumber::from(row_ord)));
                    }
                }
            }
        }
        let next_filled = usize::from(self.filled_columns()).max(source_width);
        self.set_filled_columns(Count::from(next_filled));
        self.set_rows(RowCount::from(
            usize::from(self.rows()).saturating_add(row_len),
        ));
        self.tables()
            .rooms()
            .leave_rows(start, source_rows, source_rows);
    }

    fn finish(mut self) -> WorkerTable<P, I> {
        let rows = self.rows();
        let start = self.instruments().enter(StorePoint::WriterFinish.into());
        let width = columns(self.shape()).len();
        if self.columns_mut().len() < width {
            self.columns_mut().resize_with(width, Vec::new);
        }
        self.mark_finished();
        let shape = self.shape().clone();
        let cols = core::mem::take(self.columns_mut());
        let table = self.tables().wrap_owned(shape, rows, cols);
        self.tables().rooms().leave_rows(start, rows, rows);
        table
    }
}

impl<P: ColumnPool, I: Instruments> TableFill for WorkerWriter<P, I> {
    fn take(&mut self) -> Vec<CellWord> {
        let start = self.instruments().enter(StorePoint::FillTake.into());
        let idx = usize::from(self.next_take()).max(usize::from(self.filled_columns()));
        let buffer = if idx < usize::from(self.pre_acquired())
            && let Some(slot) = self.columns_mut().get_mut(idx)
        {
            let mut taken = core::mem::take(slot);
            taken.clear();
            taken
        } else {
            let effective_room = if usize::from(self.rows()) > 0 {
                self.rows()
            } else {
                self.room_hint()
            };
            let mut single = PoolColumns::with_capacity(Count::from(1));
            self.pool()
                .take(effective_room, Count::from(1), &mut single);
            single.into_vec().pop().unwrap_or_default()
        };
        self.set_next_take(Count::from(idx.saturating_add(1)));
        self.instruments().leave(start, &[]);
        buffer
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let start = self.instruments().enter(StorePoint::FillColumn.into());
        install_writer_column(self, cells);
        self.instruments().leave(start, &[]);
    }
}

/// Installs `cells` into the next writer slot, returning any displaced pre-acquired buffer to the pool.
fn install_writer_column<P, I>(writer: &mut WorkerWriter<P, I>, cells: Vec<CellWord>)
where
    P: ColumnPool,
    I: Instruments,
{
    let len = RowCount::from(cells.len());
    let filled = usize::from(writer.filled_columns());
    if filled == 0 {
        writer.set_rows(len);
    }
    let displaced = if let Some(slot) = writer.columns_mut().get_mut(filled) {
        core::mem::replace(slot, cells)
    } else {
        writer.columns_mut().push(cells);
        Vec::new()
    };
    if displaced.capacity() > 0 {
        let mut returned = writer.pool().list(Count::from(1));
        returned.as_mut_vec().push(displaced);
        writer.pool().give(returned);
    }
    writer.set_filled_columns(Count::from(filled.saturating_add(1)));
}

impl<P: ColumnPool, I: Instruments> TableFill for WorkerFiller<P, I> {
    fn take(&mut self) -> Vec<CellWord> {
        let start = self.instruments().enter(StorePoint::FillTake.into());
        let buffer = self.pop_available();
        self.instruments().leave(start, &[]);
        buffer
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let start = self.instruments().enter(StorePoint::FillColumn.into());
        self.push_submitted(cells);
        self.instruments().leave(start, &[]);
    }
}
