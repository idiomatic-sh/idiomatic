//! `WriterService`, `TableWriteServicePort`, `TableFillServicePort`, and validated-fill construction for `WorkerWriter` and `FillWriter`.
use super::interface::WorkerWriterServicePort;
use super::types::{FillerParts, RetentionMode, WriteState};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_column::types::ColumnCache;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_table::types::FilledInner;
use crate::tables::types::{StoreOutcome, StorePoint};
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::column_pool::types::PoolColumns;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, RowCount};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use std::cell::OnceCell;

use std::rc::Rc;

/// A computed or retained table being written; unfinished drops return acquired columns through `P::give`.
#[derive(Debug)]
pub(super) struct WorkerWriter<C: WorkerTableServicePort> {
    /// Declared shape being written.
    pub(super) shape: Shape,
    /// Acquired or retained column buffers.
    pub(super) columns: Vec<Vec<CellWord>>,
    /// Number of columns pre-acquired in `columns` at open time.
    pub(super) pre_acquired: Count,
    /// Next column slot eligible for `TableFillServicePort::take` without extra pool borrowing.
    pub(super) next_take: Count,
    /// Initial row-room hint supplied at open time.
    pub(super) room_hint: RowCount,
    /// Count of columns populated so far.
    pub(super) filled_columns: Count,
    /// Number of rows written so far.
    pub(super) rows: RowCount,
    /// Shared worker context holding pool, instruments, room, index, and table services.
    pub(crate) context: Rc<C>,
    /// Open vs finished lifecycle state for `Drop`.
    pub(super) state: WriteState,
    /// Pooled vs retained lifecycle policy for column installation, finishing, and drop.
    pub(super) retention: RetentionMode,
    /// Retained cell capacity currently charged to `ColumnPoolServicePort` (`0` for pooled writers).
    pub(super) retained_cells: Count,
}

impl<C: WorkerTableServicePort> Drop for WorkerWriter<C> {
    fn drop(&mut self) {
        if self.state == WriteState::Finished {
            return;
        }
        let columns = core::mem::take(&mut self.columns);
        match self.retention {
            RetentionMode::Retained => {
                self.context
                    .pool()
                    .give_retained(self.retained_cells, PoolColumns(columns));
            }
            RetentionMode::Pooled => {
                if !columns.is_empty() || columns.capacity() > 0 {
                    self.context.pool().give(PoolColumns(columns));
                }
            }
        }
    }
}

/// A language's fill being written column by column using columns from the worker's bounded `ColumnPoolServicePort`.
#[derive(Debug)]
pub(super) struct FillWriter<C: WorkerTableServicePort> {
    /// Declared shape being filled.
    pub(super) shape: Shape,
    /// Reusable columns popped and ready for `TableFillServicePort::take` (reversed for O(1) pop).
    pub(super) available: Vec<Vec<CellWord>>,
    /// Columns submitted via `TableFillServicePort::column`.
    pub(super) submitted: Vec<Vec<CellWord>>,
    /// Shared worker context holding the bounded pool and measuring adapter.
    pub(crate) context: Rc<C>,
}

impl<C: WorkerTableServicePort> Drop for FillWriter<C> {
    fn drop(&mut self) {
        let mut unused = core::mem::take(&mut self.available);
        if !unused.is_empty() {
            unused.reverse();
            self.context.return_fill_columns(unused);
        }
        let unsubmitted = core::mem::take(&mut self.submitted);
        if !unsubmitted.is_empty() {
            self.context.return_fill_columns(unsubmitted);
        }
    }
}

impl<C: WorkerTableServicePort> WorkerWriter<C> {
    /// Constructs an open `WorkerWriter` over `columns` sharing `context`.
    #[must_use = "discarding the writer drops its acquired columns"]
    pub(crate) fn from_parts(
        shape: Shape,
        columns: Vec<Vec<CellWord>>,
        room_hint: RowCount,
        context: Rc<C>,
    ) -> Self {
        Self::from_parts_with_retained(
            shape,
            columns,
            room_hint,
            context,
            RetentionMode::Pooled,
            Count::from(0),
        )
    }

    /// Constructs an open `WorkerWriter` carrying `retained_cells` accounted against `ColumnPoolServicePort`.
    #[must_use = "discarding the writer drops its acquired columns"]
    fn from_parts_with_retained(
        shape: Shape,
        columns: Vec<Vec<CellWord>>,
        room_hint: RowCount,
        context: Rc<C>,
        retention: RetentionMode,
        retained_cells: Count,
    ) -> Self {
        let pre_acquired = Count::from(columns.len());
        Self {
            shape,
            columns,
            pre_acquired,
            next_take: Count::from(0),
            room_hint,
            filled_columns: Count::from(0),
            rows: RowCount::from(0),
            context,
            state: WriteState::Open,
            retention,
            retained_cells,
        }
    }

    /// Borrows the writer's shape.
    fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Borrows the writer's mutable column buffers.
    fn columns_mut(&mut self) -> &mut Vec<Vec<CellWord>> {
        &mut self.columns
    }

    /// Returns how many columns were pre-acquired at open time.
    fn pre_acquired(&self) -> Count {
        self.pre_acquired
    }

    /// Returns the next column index eligible for `TableFillServicePort::take`.
    fn next_take(&self) -> Count {
        self.next_take
    }

    /// Updates the next column index eligible for `TableFillServicePort::take`.
    fn set_next_take(&mut self, index: Count) {
        self.next_take = index;
    }

    /// Returns the row-room hint supplied when this writer was opened.
    fn room_hint(&self) -> RowCount {
        self.room_hint
    }

    /// Returns how many columns have been populated so far.
    fn filled_columns(&self) -> Count {
        self.filled_columns
    }

    /// Updates how many columns have been populated so far.
    fn set_filled_columns(&mut self, count: Count) {
        self.filled_columns = count;
    }

    /// Returns how many rows have been written so far.
    fn rows(&self) -> RowCount {
        self.rows
    }

    /// Updates how many rows have been written so far.
    fn set_rows(&mut self, rows: RowCount) {
        self.rows = rows;
    }

    /// Borrows the shared worker context.
    fn context(&self) -> &Rc<C> {
        &self.context
    }

    /// Marks the writer finished so `Drop` will not return its columns to the pool.
    fn mark_finished(&mut self) {
        self.state = WriteState::Finished;
    }

    /// Append projected cell streams into the preallocated destination.
    fn extend_columns(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        let width = columns.len();
        if self.columns_mut().len() < width {
            self.columns_mut().resize_with(width, Vec::new);
        }
        for (dst, source) in self.columns_mut().iter_mut().zip(columns) {
            dst.reserve(usize::from(rows));
            dst.extend(source);
        }
        self.set_filled_columns(Count::from(usize::from(self.filled_columns()).max(width)));
        self.set_rows(RowCount::from(
            usize::from(self.rows()).saturating_add(usize::from(rows)),
        ));
    }

    /// Installs `cells` into the next writer slot, returning any displaced pre-acquired buffer to
    /// the pool (or reconciling retained capacity when this writer is retained).
    fn install_column(&mut self, cells: Vec<CellWord>) {
        let len = RowCount::from(cells.len());
        let filled = usize::from(self.filled_columns());
        if filled == 0 {
            self.set_rows(len);
        }
        let displaced = if let Some(slot) = self.columns_mut().get_mut(filled) {
            core::mem::replace(slot, cells)
        } else {
            self.columns_mut().push(cells);
            Vec::new()
        };
        match self.retention {
            RetentionMode::Retained => {
                drop(displaced);
                let total_cap: usize = self
                    .columns
                    .iter()
                    .map(Vec::capacity)
                    .fold(0_usize, usize::saturating_add);
                self.retained_cells = self
                    .context
                    .pool()
                    .recharge_retained(self.retained_cells, Count::from(total_cap));
            }
            RetentionMode::Pooled => {
                if displaced.capacity() > 0 {
                    let mut returned = self.context().pool().list(Count::from(1));
                    returned.0.push(displaced);
                    self.context().pool().give(returned);
                }
            }
        }
        self.set_filled_columns(Count::from(filled.saturating_add(1)));
    }
}

impl<C: WorkerTableServicePort> FillWriter<C> {
    /// Creates a `FillWriter` backed by pooled `available` columns from the worker's `ColumnPoolServicePort`.
    #[must_use = "discarding the filler drops its reusable fill columns"]
    pub(crate) fn from_parts(
        shape: Shape,
        available: Vec<Vec<CellWord>>,
        width: Count,
        context: Rc<C>,
    ) -> Self {
        Self {
            shape,
            available,
            submitted: Vec::with_capacity(usize::from(width)),
            context,
        }
    }

    /// Pops one reusable cleared column vector from the pre-acquired fill columns.
    fn pop_available(&mut self) -> Vec<CellWord> {
        let mut buffer = self.available.pop().unwrap_or_default();
        buffer.clear();
        buffer
    }

    /// Appends a completed column vector to the submitted fill.
    fn push_submitted(&mut self, cells: Vec<CellWord>) {
        self.submitted.push(cells);
    }

    /// Borrows the measuring adapter from the shared worker context.
    fn instruments(&self) -> &C::Kit {
        self.context.instruments()
    }

    /// Consumes the filler into its shape and submitted columns, returning unused columns to the pool.
    fn into_parts(mut self) -> FillerParts {
        let mut unused = core::mem::take(&mut self.available);
        if !unused.is_empty() {
            unused.reverse();
            self.context.return_fill_columns(unused);
        }
        FillerParts {
            shape: self.shape.clone(),
            submitted: core::mem::take(&mut self.submitted),
        }
    }
}

/// Last owner of a validated fill returns its columns to the provider pool.
#[derive(Debug)]
pub(super) struct FillLease<C: WorkerTableServicePort> {
    /// Provider columns and once-installed word map.
    inner: Rc<FilledInner>,
    /// Resource owner retained until the last shared fill is released.
    context: Rc<C>,
}
impl<C: WorkerTableServicePort> AsRef<FilledInner> for FillLease<C> {
    fn as_ref(&self) -> &FilledInner {
        &self.inner
    }
}
impl<C: WorkerTableServicePort> Clone for FillLease<C> {
    fn clone(&self) -> Self {
        Self::from_parts(Rc::clone(&self.inner), Rc::clone(&self.context))
    }
}
impl<C: WorkerTableServicePort> Drop for FillLease<C> {
    fn drop(&mut self) {
        if let Some(filled) = Rc::get_mut(&mut self.inner) {
            self.context.indexes().recycle(&mut filled.indexes);
            let columns = core::mem::take(&mut filled.columns);
            if !columns.is_empty() {
                self.context.return_fill_columns(columns);
            }
        }
    }
}
impl<C: WorkerTableServicePort> FillLease<C> {
    /// Wraps a validated `FilledInner` together with its shared worker context.
    #[must_use = "discarding the validated fill drops its filled columns"]
    pub(super) fn from_parts(inner: Rc<FilledInner>, context: Rc<C>) -> Self {
        Self { inner, context }
    }
}

/// Open pooled, retained and provider-owned table writers.
pub(super) struct WorkerWriterService<C, I>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
{
    /// Injected context.
    context: Rc<C>,
    /// Injected instruments.
    instruments: I,
}
impl<C, I> WorkerWriterService<C, I>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(context: Rc<C>, instruments: I) -> Self {
        Self {
            context,
            instruments,
        }
    }
}
impl<C, I> WorkerWriterServicePort<C> for WorkerWriterService<C, I>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
{
    type Writer = WorkerWriter<C>;
    type Filler = FillWriter<C>;
    type Validated = FillLease<C>;
    fn publish_fill(&self, slot: &Self::Validated) -> C::Table {
        slot.context.wrap_filled(Rc::clone(&slot.inner))
    }
    /// Opens a pooled `WorkerWriter` for the full width of `prepared`.
    fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> Self::Writer {
        let start = self.instruments.enter(StorePoint::TablesWrite.into());
        let width = Count::from(prepared.shape.as_ref().len());
        let mut cols = self.context.pool().list(width);
        if usize::from(width) > 0 {
            self.context.pool().take(room, width, &mut cols);
        }
        let writer = Self::Writer::from_parts(
            prepared.shape.clone(),
            cols.0,
            room,
            Rc::clone(&self.context),
        );
        self.context.rooms().leave_rows(start, room, room);
        writer
    }

    /// Opens a pooled `WorkerWriter` acquiring only `prefix_width` columns so computed tails adopt cleanly.
    fn open_prefix(
        &self,
        prepared: &PreparedShape,
        prefix_width: Count,
        source_rows: RowCount,
    ) -> Self::Writer {
        let total_width = Count::from(prepared.shape.as_ref().len());
        let mut cols = self.context.pool().list(total_width);
        if usize::from(prefix_width) > 0 {
            self.context
                .pool()
                .take(source_rows, prefix_width, &mut cols);
        }
        Self::Writer::from_parts(
            prepared.shape.clone(),
            cols.0,
            source_rows,
            Rc::clone(&self.context),
        )
    }

    /// Opens a retained `WorkerWriter` allocating exact `room` capacity through `ColumnPoolServicePort`
    /// accounting so retained tables cannot bypass the thread's pool budget.
    fn open_retained(&self, prepared: &PreparedShape, room: RowCount) -> Self::Writer {
        let width = Count::from(prepared.shape.as_ref().len());
        let mut cols = self.context.pool().list(width);
        let charged = if usize::from(width) > 0 {
            self.context.pool().take_retained(room, width, &mut cols)
        } else {
            Count::from(0)
        };
        Self::Writer::from_parts_with_retained(
            prepared.shape.clone(),
            cols.0,
            room,
            Rc::clone(&self.context),
            RetentionMode::Retained,
            charged,
        )
    }

    /// Opens a `FillWriter` backed by the worker's bounded `ColumnPoolServicePort`.
    fn open_filler(&self, prepared: &PreparedShape) -> Self::Filler {
        let width = Count::from(prepared.shape.as_ref().len());
        let mut available = self.context.take_fill_columns(width);
        available.reverse();
        Self::Filler::from_parts(
            prepared.shape.clone(),
            available,
            width,
            Rc::clone(&self.context),
        )
    }
}

impl<C: WorkerTableServicePort> TableWriteServicePort for WorkerWriter<C> {
    type Table = C::Table;

    fn row(&mut self, cells: &[CellWord]) {
        let width = self.shape().as_ref().len();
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
        let start = self
            .context()
            .instruments()
            .enter(StorePoint::WriterColumn.into());
        self.install_column(cells);
        self.context().rooms().leave_rows(start, len, len);
    }

    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        let start = self
            .context()
            .instruments()
            .enter(StorePoint::WriterGather.into());
        self.extend_columns(columns, rows);
        self.context().rooms().leave_rows(start, rows, rows);
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        let start = self
            .context()
            .instruments()
            .enter(StorePoint::WriterAppend.into());
        self.extend_columns(columns, rows);
        self.context().rooms().leave_rows(start, rows, rows);
    }
    fn finish(mut self) -> C::Table {
        let rows = self.rows();
        let start = self
            .context()
            .instruments()
            .enter(StorePoint::WriterFinish.into());
        let width = self.shape().as_ref().len();
        if self.columns_mut().len() < width {
            self.columns_mut().resize_with(width, Vec::new);
        }
        self.mark_finished();
        let shape = self.shape().clone();
        let mut cols = core::mem::take(self.columns_mut());
        let row_len = usize::from(rows);
        if row_len > 0 {
            let mut oversized: Vec<Vec<CellWord>> = Vec::new();
            let max_slack_cap = row_len.saturating_mul(4).max(256);
            for col in &mut cols {
                if col.capacity() > max_slack_cap {
                    let compact = col.clone();
                    let big = core::mem::replace(col, compact);
                    oversized.push(big);
                }
            }
            if !oversized.is_empty() {
                match self.retention {
                    RetentionMode::Retained => drop(oversized),
                    RetentionMode::Pooled => self.context().return_fill_columns(oversized),
                }
            }
        }
        let retained = match self.retention {
            RetentionMode::Retained => {
                let actual_cap: usize = cols
                    .iter()
                    .map(Vec::capacity)
                    .fold(0_usize, usize::saturating_add);
                self.context()
                    .pool()
                    .recharge_retained(self.retained_cells, Count::from(actual_cap))
            }
            RetentionMode::Pooled => Count::from(0),
        };
        let table = self
            .context()
            .wrap_owned_with_retained(shape, rows, cols, retained);
        self.context().rooms().leave_rows(start, rows, rows);
        table
    }
}

impl<C: WorkerTableServicePort> TableFillServicePort for WorkerWriter<C> {
    fn take(&mut self) -> Vec<CellWord> {
        let start = self
            .context()
            .instruments()
            .enter(StorePoint::FillTake.into());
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
            let mut single = PoolColumns(Vec::with_capacity(1));
            self.context()
                .pool()
                .take(effective_room, Count::from(1), &mut single);
            single.0.pop().unwrap_or_default()
        };
        self.set_next_take(Count::from(idx.saturating_add(1)));
        self.context().instruments().leave(start, &[]);
        buffer
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let start = self
            .context()
            .instruments()
            .enter(StorePoint::FillColumn.into());
        self.install_column(cells);
        self.context().instruments().leave(start, &[]);
    }
}

impl<C: WorkerTableServicePort> TableFillServicePort for FillWriter<C> {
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

impl<C: WorkerTableServicePort> FillWriterServicePort for FillWriter<C> {
    type Validated = FillLease<C>;
    fn filled(self) -> Result<Self::Validated, TableError> {
        let context = Rc::clone(&self.context);
        let parts = self.into_parts();
        let start = context.instruments().enter(StorePoint::TablesFilled.into());
        let FillerParts {
            shape,
            mut submitted,
        } = parts;
        let expected_width = shape.as_ref().len();
        let submitted_width = submitted.len();
        let rows = submitted.first().map_or(0, Vec::len);

        if rows > 0 && submitted_width != expected_width {
            context.instruments().outcome(
                StorePoint::TablesFilled.into(),
                StoreOutcome::Refused.into(),
            );
            context
                .rooms()
                .leave_rows(start, RowCount::from(rows), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(submitted_width),
                shape: Count::from(expected_width),
            });
        }

        if submitted.iter().any(|column| column.len() != rows) {
            context.instruments().outcome(
                StorePoint::TablesFilled.into(),
                StoreOutcome::Refused.into(),
            );
            context
                .rooms()
                .leave_rows(start, RowCount::from(rows), RowCount::from(0));
            return Err(TableError::UnequalColumnLengths);
        }

        if submitted.len() < expected_width {
            submitted.resize_with(expected_width, Vec::new);
        }

        let row_count = RowCount::from(rows);
        let width = Count::from(expected_width);
        context
            .instruments()
            .outcome(StorePoint::TablesFilled.into(), StoreOutcome::Ok.into());
        context.rooms().leave_rows(start, row_count, row_count);

        Ok(FillLease::from_parts(
            Rc::new(FilledInner {
                shape,
                rows: row_count,
                columns: submitted,
                word_map: OnceCell::new(),
                cache: ColumnCache::from(width),
                indexes: context.indexes().new_kept(width),
            }),
            context,
        ))
    }
}
