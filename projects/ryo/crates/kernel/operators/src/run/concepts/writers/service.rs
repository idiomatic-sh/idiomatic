//! Prepare each worker-local table shape deduplicated by canonical `Shape` and open its writer.
use super::interface::{WriterGatherServicePort, WriterSessionServicePort, WritersServicePort};
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use crate::run::concepts::worker_output::types::WrittenTable;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort;
use crate::run::types::FileBuffers;
use crate::run::types::{NodeTable, PreparedShapeId, TableHandle, WriterSlot};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellKind;
use ryo_table::table::types::{CellWord, RowCount};
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain the writer selection and recorder across kernel invocations.
#[derive(Clone)]
pub(super) struct WritersService<State>(State);

/// Active file-buffer loan for opening node and temporary writers.
pub(super) struct WriterSession<'a, B> {
    /// Borrowed file buffers for this write session.
    frame: FrameLoan<&'a mut B>,
}

/// Active gather loan pairing file buffers with a bound source reader.
pub(super) struct WriterGather<'a, B, R> {
    /// Borrowed file buffers for this gather session.
    frame: FrameLoan<&'a mut B>,
    /// Bound source table reader supplying matched rows.
    reader: &'a R,
}

/// Lazy table writer bound to one prepared schema and capacity hint.
pub(super) struct DeferredWriter<'a, I, S, P, W> {
    /// Recorder chosen for the worker.
    instruments: &'a I,
    /// Worker table store receiving finished output.
    output: &'a mut S,
    /// Prepared schema shared by outputs of the same shape.
    shape: &'a P,
    /// Initial capacity hint for nonempty outputs.
    room: RowCount,
    /// Open physical table, if emission has begun.
    inner: Option<W>,
}

impl<I: Instruments> WritersService<I> {
    /// Install the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self(instruments)
    }
}

impl<I: Instruments> WritersServicePort for WritersService<I> {
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.0
    }
    type Session<'a, S>
        = WritersService<WriterSession<'a, FileBuffers<S>>>
    where
        Self: 'a,
        S: Tables + 'a;
    type Gather<'a, 'r, S>
        = WritersService<WriterGather<'a, FileBuffers<S>, S::Reader<'r>>>
    where
        Self: 'a,
        S: Tables + 'a + 'r,
        'r: 'a;
    type Writer<'a, S>
        = WritersService<DeferredWriter<'a, I, S, S::Prepared, S::Writer>>
    where
        Self: 'a,
        S: Tables + 'a;
}

impl<'a, W: WritersServicePort, S: Tables> From<(&'a W, &'a mut S, &'a S::Prepared, RowCount)>
    for WritersService<DeferredWriter<'a, W::Kit, S, S::Prepared, S::Writer>>
{
    fn from((policy, output, shape, room): (&'a W, &'a mut S, &'a S::Prepared, RowCount)) -> Self {
        Self(DeferredWriter {
            instruments: policy.observer(),
            output,
            shape,
            room,
            inner: None,
        })
    }
}

impl<I: Instruments, S: Tables> WorkerOutputServicePort
    for WritersService<DeferredWriter<'_, I, S, S::Prepared, S::Writer>>
{
    type Table = S::Table;
    fn finish_lazy(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<WrittenTable<Self::Table>, OperatorFault> {
        self.0.instruments.measure_result(
            concat!(module_path!(), stringify!(::finish_lazy)).into(),
            || match self.0.inner {
                Some(writer) => self
                    .0
                    .output
                    .finish_output(writer.finish(), outcome)
                    .map(WrittenTable::Materialized),
                None => outcome.map(|()| WrittenTable::Empty),
            },
        )
    }
    fn finish_lazy_table(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault> {
        match self.0.inner {
            Some(writer) => self.0.output.finish_output(writer.finish(), outcome),
            None => outcome.map(|()| self.0.output.write(self.0.shape, 0.into()).finish()),
        }
    }
}

impl<I: Instruments, S: Tables> RowWriteServicePort
    for WritersService<DeferredWriter<'_, I, S, S::Prepared, S::Writer>>
{
    #[inline]
    fn row(&mut self, cells: &[CellWord]) {
        TableWriteServicePort::row(self.projection(), cells);
    }
    fn project_row(
        &mut self,
        row: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) {
        RowWriteServicePort::project_row(self.projection(), row);
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        if usize::from(rows) == 0 && self.0.inner.is_none() {
            return;
        }
        RowWriteServicePort::append(self.projection(), columns, rows);
    }
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        if usize::from(rows) == 0 && self.0.inner.is_none() {
            return;
        }
        RowWriteServicePort::gather(self.projection(), columns, rows);
    }
}

impl<I: Instruments, S: Tables> ProjectionWriterServicePort
    for WritersService<DeferredWriter<'_, I, S, S::Prepared, S::Writer>>
{
    type Sink = S::Writer;
    #[inline]
    fn projection(&mut self) -> &mut Self::Sink {
        self.0
            .inner
            .get_or_insert_with(|| self.0.output.write(self.0.shape, self.0.room))
    }
}

impl<'a, W: WritersServicePort, S: Tables> From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>)>
    for WritersService<WriterSession<'a, FileBuffers<S>>>
{
    fn from((_policy, frame): (&'a W, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        Self(WriterSession { frame })
    }
}

impl<'a, 'r, W: WritersServicePort, S: Tables + 'r>
    From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>, &'a S::Reader<'r>)>
    for WritersService<WriterGather<'a, FileBuffers<S>, S::Reader<'r>>>
{
    fn from(
        (_policy, frame, reader): (&'a W, FrameLoan<&'a mut FileBuffers<S>>, &'a S::Reader<'r>),
    ) -> Self {
        Self(WriterGather { frame, reader })
    }
}

impl<S: Tables> WriterSessionServicePort<S> for WritersService<WriterSession<'_, FileBuffers<S>>> {
    fn writer(self, node: PlanNodeId, room: RowCount) -> Result<S::Writer, OperatorFault> {
        let slot = self.prepared_shape(node)?;
        let frame = self.0.frame.0;
        let prepared = frame
            .scratch
            .prepared_shapes
            .get(slot.0)
            .ok_or(OperatorFault::NotRun)?;
        Ok(frame.store.write(prepared, room))
    }
    fn temporary_writer(
        &mut self,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<S::Writer, OperatorFault> {
        let shape_slot = self.ensure_output_slot(slot, shape);
        let Some(prepared) = self.0.frame.0.scratch.prepared_shapes.get(shape_slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        Ok(self.0.frame.0.store.write(prepared, room))
    }
    fn empty_source(&mut self, node: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault> {
        let table = self
            .temporary_writer(WriterSlot::Output(node), shape, 0.into())?
            .finish();
        self.0.frame.0.scratch.temporaries.push(table.clone());
        Ok(table)
    }
    fn ensure_output_slot(&mut self, writer: WriterSlot, shape: &Shape) -> PreparedShapeId {
        let frame = &mut *self.0.frame.0;
        let state = &mut frame.scratch;
        if let WriterSlot::Output(node) = writer
            && let Some(&slot) = state.prepared.get(&node)
        {
            return slot;
        }
        let columns = shape.as_ref();
        let slot = if let Some(&slot) = state.shape_index.get(columns) {
            slot
        } else {
            let slot = PreparedShapeId(state.prepared_shapes.len());
            state.prepared_shapes.push(frame.store.prepare(shape));
            let _old = state
                .shape_index
                .insert(columns.to_vec().into_boxed_slice(), slot);
            slot
        };
        if let WriterSlot::Output(node) = writer {
            let _old = state.prepared.insert(node, slot);
        }
        slot
    }
    fn prepared_shape(&self, node: PlanNodeId) -> Result<PreparedShapeId, OperatorFault> {
        let state = &self.0.frame.0.scratch;
        state
            .prepared
            .get(&node)
            .copied()
            .filter(|slot| slot.0 < state.prepared_shapes.len())
            .ok_or(OperatorFault::NotRun)
    }
}

impl<S: Tables> WriterGatherServicePort<S>
    for WritersService<WriterGather<'_, FileBuffers<S>, S::Reader<'_>>>
{
    fn gather_keys(
        &mut self,
        shape: &Shape,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<S::Table, OperatorFault> {
        let read = self.0.reader;
        let numbers = &mut self.0.frame.0.scratch.numbers;
        numbers.0.clear();
        for key in keys {
            numbers.0.extend(read.find(column, key));
        }
        let columns = (0..usize::from(read.width()))
            .map(|index| u32::try_from(index).map(ColumnNumber::from))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let room = numbers.0.len().into();
        let mut session = WritersService(WriterSession {
            frame: FrameLoan(&mut *self.0.frame.0),
        });
        let mut writer = session.temporary_writer(WriterSlot::Source, shape, room)?;
        RowWriteServicePort::gather(
            &mut writer,
            read.gathered(&self.0.frame.0.scratch.numbers.0, &columns),
            self.0.frame.0.scratch.numbers.0.len().into(),
        );
        Ok(writer.finish())
    }
    fn gather_keys_ordered(
        &mut self,
        shape: &Shape,
        column: ColumnNumber,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<S::Table, OperatorFault> {
        let read = self.0.reader;
        let numbers = &mut self.0.frame.0.scratch.numbers;
        numbers.0.clear();
        for key in keys {
            if policy == NullKeyPolicy::SkipNull && u64::from(key) == u64::MAX {
                continue;
            }
            numbers.0.extend(read.find(column, key));
        }
        if numbers.0.len() > 1 {
            numbers.0.sort_unstable();
        }
        let columns = (0..usize::from(read.width()))
            .map(|index| u32::try_from(index).map(ColumnNumber::from))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let room = numbers.0.len().into();
        let mut session = WritersService(WriterSession {
            frame: FrameLoan(&mut *self.0.frame.0),
        });
        let mut writer = session.temporary_writer(WriterSlot::Source, shape, room)?;
        RowWriteServicePort::gather(
            &mut writer,
            read.gathered(&self.0.frame.0.scratch.numbers.0, &columns),
            self.0.frame.0.scratch.numbers.0.len().into(),
        );
        Ok(writer.finish())
    }
}

impl<S: Tables> WriterStoreServicePort for S {
    fn publish_output(
        &mut self,
        value: WrittenTable<Self::Table>,
    ) -> NodeTable<TableHandle<Self::Table>> {
        let WrittenTable::Materialized(table) = value else {
            return NodeTable::Empty;
        };
        if usize::from(self.read(&table).rows()) == 0 {
            self.release(table);
            NodeTable::Empty
        } else {
            NodeTable::Materialized(TableHandle::Owned(table))
        }
    }

    fn finish_output(
        &mut self,
        table: Self::Table,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault> {
        match outcome {
            Ok(()) => Ok(table),
            Err(fault) => {
                self.release(table);
                Err(fault)
            }
        }
    }
}

impl<T> From<WrittenTable<T>> for Option<T> {
    fn from(output: WrittenTable<T>) -> Self {
        match output {
            WrittenTable::Empty => None,
            WrittenTable::Materialized(table) => Some(table),
        }
    }
}
