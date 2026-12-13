//! `WriterService`, `TableWrite`, `TableFill`, and validated-fill construction for `WorkerWriter` and `WorkerFiller`.

use super::interface::{FilledSlot, Writers};
use super::types::{
    FillerParts, RetentionMode, ValidatedFill, WorkerFiller, WorkerWriter, WriteState,
};
use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_column::service::new_cache;
use crate::tables::concepts::worker_table::interface::{FillColumns as _, TableHandles as _};
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTable};
use crate::tables::types::{StoreOutcome, StorePoint};
use instrumentation::Instruments;
use ryo_table::table::service::columns;
use ryo_table::{
    CellWord, ColumnNumber, ColumnRead as _, Count, RowCount, RowNumber, Shape, TableColumns,
    TableError, TableFill, TableWrite,
};
use std::cell::OnceCell;
use std::rc::Rc;

impl<P: ColumnPool, I> WorkerWriter<P, I> {
    /// Constructs an open `WorkerWriter` over `columns` sharing `context`.
    #[must_use = "discarding the writer drops its acquired columns"]
    pub(crate) fn from_parts(
        shape: Shape,
        columns: Vec<Vec<CellWord>>,
        room_hint: RowCount,
        context: Rc<TableService<P, I>>,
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

    /// Constructs an open `WorkerWriter` carrying `retained_cells` accounted against `ColumnPool`.
    #[must_use = "discarding the writer drops its acquired columns"]
    pub(crate) fn from_parts_with_retained(
        shape: Shape,
        columns: Vec<Vec<CellWord>>,
        room_hint: RowCount,
        context: Rc<TableService<P, I>>,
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
}

impl<P: ColumnPool, I> WorkerFiller<P, I> {
    /// Creates a `WorkerFiller` backed by pooled `available` columns from the worker's `ColumnPool`.
    #[must_use = "discarding the filler drops its reusable fill columns"]
    pub(crate) fn from_parts(
        shape: Shape,
        available: Vec<Vec<CellWord>>,
        width: Count,
        context: Rc<TableService<P, I>>,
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
    fn instruments(&self) -> &I {
        &self.context.instruments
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

impl<P: ColumnPool, I> ValidatedFill<P, I> {
    /// Wraps a validated `FilledInner` together with its shared worker context.
    #[must_use = "discarding the validated fill drops its filled columns"]
    pub(crate) fn from_parts(inner: Rc<FilledInner>, context: Rc<TableService<P, I>>) -> Self {
        Self { inner, context }
    }
}

impl<P: ColumnPool, I: Instruments> FilledSlot<P, I> for ValidatedFill<P, I> {
    fn inner(&self) -> &FilledInner {
        &self.inner
    }
    fn bound(&self) -> WorkerTable<P, I> {
        self.context.wrap_filled(Rc::clone(&self.inner))
    }
}

/// Opens pooled, prefix, retained, and filled writers and validates completed language fills.
#[derive(Debug)]
pub(crate) struct WriterService<P, I> {
    /// Shared worker context supplying pool, instruments, room, and index services.
    context: Rc<TableService<P, I>>,
    /// Recorder for fill validation.
    instruments: I,
}

impl<P, I: Instruments> WriterService<P, I> {
    /// Constructs a writer service over a shared worker context.
    #[must_use = "discarding the writer service drops its worker context handle"]
    pub(crate) const fn new(context: Rc<TableService<P, I>>, instruments: I) -> Self {
        Self {
            context,
            instruments,
        }
    }
}

impl<P: ColumnPool, I: Instruments> Writers<P, I> for WriterService<P, I> {
    /// Opens a pooled `WorkerWriter` for the full width of `prepared`.
    fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<P, I> {
        let width = Count::from(columns(prepared.shape()).len());
        let mut cols = self.context.pool.list(width);
        if usize::from(width) > 0 {
            self.context.pool.take(room, width, &mut cols);
        }
        WorkerWriter::from_parts(
            prepared.shape().clone(),
            cols.into_vec(),
            room,
            Rc::clone(&self.context),
        )
    }

    /// Opens a pooled `WorkerWriter` acquiring only `prefix_width` columns so computed tails adopt cleanly.
    fn open_prefix(
        &self,
        prepared: &PreparedShape,
        prefix_width: Count,
        source_rows: RowCount,
    ) -> WorkerWriter<P, I> {
        let total_width = Count::from(columns(prepared.shape()).len());
        let mut cols = self.context.pool.list(total_width);
        if usize::from(prefix_width) > 0 {
            self.context.pool.take(source_rows, prefix_width, &mut cols);
        }
        WorkerWriter::from_parts(
            prepared.shape().clone(),
            cols.into_vec(),
            source_rows,
            Rc::clone(&self.context),
        )
    }

    /// Opens a retained `WorkerWriter` allocating exact `room` capacity through `ColumnPool`
    /// accounting so retained tables cannot bypass the thread's pool budget.
    fn open_retained(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<P, I> {
        let width = Count::from(columns(prepared.shape()).len());
        let mut cols = self.context.pool.list(width);
        let charged = if usize::from(width) > 0 {
            self.context.pool.take_retained(room, width, &mut cols)
        } else {
            Count::from(0)
        };
        WorkerWriter::from_parts_with_retained(
            prepared.shape().clone(),
            cols.into_vec(),
            room,
            Rc::clone(&self.context),
            RetentionMode::Retained,
            charged,
        )
    }

    /// Opens a `WorkerFiller` backed by the worker's bounded `ColumnPool`.
    fn open_filler(&self, prepared: &PreparedShape) -> WorkerFiller<P, I> {
        let width = Count::from(columns(prepared.shape()).len());
        let mut available = self.context.take_fill_columns(width);
        available.reverse();
        WorkerFiller::from_parts(
            prepared.shape().clone(),
            available,
            width,
            Rc::clone(&self.context),
        )
    }

    /// Validates a submitted `WorkerFiller`, returning `ValidatedFill` or dropping malformed columns.
    ///
    /// # Errors
    ///
    /// Returns `TableError::WrongColumnCount` if the first column has rows and the column count
    /// disagrees with `shape`, or `TableError::UnequalColumnLengths` if any column length differs.
    fn validate_fill(&self, fill: WorkerFiller<P, I>) -> Result<ValidatedFill<P, I>, TableError> {
        let start = self.instruments.enter(StorePoint::TablesFilled.into());
        let FillerParts {
            shape,
            mut submitted,
        } = fill.into_parts();
        let expected_width = columns(&shape).len();
        let submitted_width = submitted.len();
        let rows = submitted.first().map_or(0, Vec::len);

        if rows > 0 && submitted_width != expected_width {
            self.instruments.outcome(
                StorePoint::TablesFilled.into(),
                StoreOutcome::Refused.into(),
            );
            self.context
                .rooms
                .leave_rows(start, RowCount::from(rows), RowCount::from(0));
            return Err(TableError::WrongColumnCount {
                filled: Count::from(submitted_width),
                shape: Count::from(expected_width),
            });
        }

        if submitted.iter().any(|column| column.len() != rows) {
            self.instruments.outcome(
                StorePoint::TablesFilled.into(),
                StoreOutcome::Refused.into(),
            );
            self.context
                .rooms
                .leave_rows(start, RowCount::from(rows), RowCount::from(0));
            return Err(TableError::UnequalColumnLengths);
        }

        if submitted.len() < expected_width {
            submitted.resize_with(expected_width, Vec::new);
        }

        let row_count = RowCount::from(rows);
        let width = Count::from(expected_width);
        self.instruments
            .outcome(StorePoint::TablesFilled.into(), StoreOutcome::Ok.into());
        self.context.rooms.leave_rows(start, row_count, row_count);

        Ok(ValidatedFill::from_parts(
            Rc::new(FilledInner {
                shape,
                rows: row_count,
                columns: submitted,
                word_map: OnceCell::new(),
                cache: new_cache(width),
                indexes: self.context.indexes.new_kept(width),
            }),
            Rc::clone(&self.context),
        ))
    }
}

impl<P: ColumnPool, I: Instruments> WorkerWriter<P, I> {
    /// Installs `cells` into the next writer slot, returning any displaced pre-acquired buffer to
    /// the pool (or reconciling retained capacity when this writer is retained).
    fn install_column(&mut self, cells: Vec<CellWord>) {
        let len = RowCount::from(cells.len());
        let filled = usize::from(self.filled_columns);
        if filled == 0 {
            self.rows = len;
        }
        let displaced = if let Some(slot) = self.columns.get_mut(filled) {
            core::mem::replace(slot, cells)
        } else {
            self.columns.push(cells);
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
                    .pool
                    .recharge_retained(self.retained_cells, Count::from(total_cap));
            }
            RetentionMode::Pooled => {
                if displaced.capacity() > 0 {
                    let mut returned = self.context.pool.list(Count::from(1));
                    returned.as_mut_vec().push(displaced);
                    self.context.pool.give(returned);
                }
            }
        }
        self.filled_columns = Count::from(filled.saturating_add(1));
    }
}

impl<P: ColumnPool, I: Instruments> TableWrite for WorkerWriter<P, I> {
    type Table = WorkerTable<P, I>;

    fn row(&mut self, cells: &[CellWord]) {
        let width = columns(&self.shape).len();
        if self.columns.len() < width {
            self.columns.resize_with(width, Vec::new);
        }
        for (dst, &cell) in self.columns.iter_mut().zip(cells.iter()) {
            dst.push(cell);
        }
        self.filled_columns = Count::from(width);
        self.rows = RowCount::from(usize::from(self.rows).saturating_add(1));
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let len = RowCount::from(cells.len());
        let start = self
            .context
            .instruments
            .enter(StorePoint::WriterColumn.into());
        self.install_column(cells);
        self.context.rooms.leave_rows(start, len, len);
    }

    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        let start = self
            .context
            .instruments
            .enter(StorePoint::WriterGather.into());
        if self.columns.len() < columns.len() {
            self.columns.resize_with(columns.len(), Vec::new);
        }
        for (dst, &src_col) in self.columns.iter_mut().zip(columns.iter()) {
            let cursor = from.column(src_col);
            dst.reserve(rows.len());
            for &row in rows {
                dst.push(cursor.at(row));
            }
        }
        let next_filled = usize::from(self.filled_columns).max(columns.len());
        self.filled_columns = Count::from(next_filled);
        let added = RowCount::from(rows.len());
        self.rows = RowCount::from(usize::from(self.rows).saturating_add(rows.len()));
        self.context.rooms.leave_rows(start, added, added);
    }

    fn append(&mut self, from: &impl TableColumns) {
        let source_rows = from.rows();
        let row_len = usize::from(source_rows);
        let source_width = usize::from(from.width());
        let start = self
            .context
            .instruments
            .enter(StorePoint::WriterAppend.into());
        if self.columns.len() < source_width {
            self.columns.resize_with(source_width, Vec::new);
        }
        for col_idx in 0..source_width {
            if let Ok(ordinal) = u32::try_from(col_idx)
                && let Some(dst) = self.columns.get_mut(col_idx)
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
        let next_filled = usize::from(self.filled_columns).max(source_width);
        self.filled_columns = Count::from(next_filled);
        self.rows = RowCount::from(usize::from(self.rows).saturating_add(row_len));
        self.context
            .rooms
            .leave_rows(start, source_rows, source_rows);
    }

    fn finish(mut self) -> WorkerTable<P, I> {
        let rows = self.rows;
        let start = self
            .context
            .instruments
            .enter(StorePoint::WriterFinish.into());
        let width = columns(&self.shape).len();
        if self.columns.len() < width {
            self.columns.resize_with(width, Vec::new);
        }
        self.state = WriteState::Finished;
        let shape = self.shape.clone();
        let mut cols = core::mem::take(&mut self.columns);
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
                    RetentionMode::Pooled => self.context.return_fill_columns(oversized),
                }
            }
        }
        let retained = match self.retention {
            RetentionMode::Retained => {
                let actual_cap: usize = cols
                    .iter()
                    .map(Vec::capacity)
                    .fold(0_usize, usize::saturating_add);
                self.context
                    .pool
                    .recharge_retained(self.retained_cells, Count::from(actual_cap))
            }
            RetentionMode::Pooled => Count::from(0),
        };
        let table = self
            .context
            .wrap_owned_with_retained(shape, rows, cols, retained);
        self.context.rooms.leave_rows(start, rows, rows);
        table
    }
}

impl<P: ColumnPool, I: Instruments> TableFill for WorkerWriter<P, I> {
    fn take(&mut self) -> Vec<CellWord> {
        let start = self.context.instruments.enter(StorePoint::FillTake.into());
        let idx = usize::from(self.next_take).max(usize::from(self.filled_columns));
        let buffer = if idx < usize::from(self.pre_acquired)
            && let Some(slot) = self.columns.get_mut(idx)
        {
            let mut taken = core::mem::take(slot);
            taken.clear();
            taken
        } else {
            let effective_room = if usize::from(self.rows) > 0 {
                self.rows
            } else {
                self.room_hint
            };
            let mut single = PoolColumns::with_capacity(Count::from(1));
            self.context
                .pool
                .take(effective_room, Count::from(1), &mut single);
            single.into_vec().pop().unwrap_or_default()
        };
        self.next_take = Count::from(idx.saturating_add(1));
        self.context.instruments.leave(start, &[]);
        buffer
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        let start = self
            .context
            .instruments
            .enter(StorePoint::FillColumn.into());
        self.install_column(cells);
        self.context.instruments.leave(start, &[]);
    }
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
