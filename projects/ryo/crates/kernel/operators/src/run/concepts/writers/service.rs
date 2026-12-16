//! Prepare each worker-local table shape deduplicated by canonical `Shape` and open its writer.
use super::interface::WritersServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use crate::run::concepts::worker_output::types::WrittenTable;
use crate::run::concepts::writer_store::interface::{
    PreparedOutput, WriterSessionServicePort, WriterStoreServicePort,
};
use crate::run::types::{NodeTable, PreparedShapeId, TableHandle, WorkerStorage, WriterSlot};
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
pub(super) struct WritersService<I, Output = ()> {
    /// Recorder chosen for the worker.
    instruments: I,
    /// A scoped destination only exists during a write.
    output: Output,
}

impl<I: Instruments> WritersService<I> {
    /// Install the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            output: (),
        }
    }
}

impl<I: Instruments> WritersServicePort for WritersService<I> {
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.instruments
    }
    type Writer<'a, S>
        = WritersService<&'a I, OpenOutput<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
}

impl<'a, W: WritersServicePort, S: Tables> From<(&'a W, &'a mut S, &'a S::Prepared, RowCount)>
    for WritersService<&'a W::Kit, OpenOutput<'a, S>>
{
    fn from((policy, store, shape, room): (&'a W, &'a mut S, &'a S::Prepared, RowCount)) -> Self {
        Self {
            instruments: policy.observer(),
            output: OpenOutput {
                store,
                shape,
                room,
                inner: None,
            },
        }
    }
}

/// One borrowed destination. Physical allocation waits for the first write.
pub(super) struct OpenOutput<'a, S: Tables> {
    /// Store owning this output and any partial result.
    store: &'a mut S,
    /// Prepared schema shared by outputs of the same shape.
    shape: &'a S::Prepared,
    /// Initial capacity hint for nonempty outputs.
    room: RowCount,
    /// Open physical table, if emission has begun.
    inner: Option<S::Writer>,
}

impl<I: Instruments, S: Tables> WorkerOutputServicePort for WritersService<&I, OpenOutput<'_, S>> {
    type Table = S::Table;
    fn finish_lazy(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<WrittenTable<Self::Table>, OperatorFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::finish_lazy)).into(),
            || match self.output.inner {
                Some(writer) => self
                    .output
                    .store
                    .finish_output(writer, outcome)
                    .map(WrittenTable::Materialized),
                None => outcome.map(|()| WrittenTable::Empty),
            },
        )
    }
    fn finish_lazy_table(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault> {
        match self.output.inner {
            Some(writer) => self.output.store.finish_output(writer, outcome),
            None => outcome.map(|()| {
                self.output
                    .store
                    .write(self.output.shape, 0.into())
                    .finish()
            }),
        }
    }
}

impl<I: Instruments, S: Tables> RowWriteServicePort for WritersService<&I, OpenOutput<'_, S>> {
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
        if usize::from(rows) == 0 && self.output.inner.is_none() {
            return;
        }
        RowWriteServicePort::append(self.projection(), columns, rows);
    }
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        if usize::from(rows) == 0 && self.output.inner.is_none() {
            return;
        }
        RowWriteServicePort::gather(self.projection(), columns, rows);
    }
}

impl<I: Instruments, S: Tables> ProjectionWriterServicePort
    for WritersService<&I, OpenOutput<'_, S>>
{
    type Sink = S::Writer;
    #[inline]
    fn projection(&mut self) -> &mut Self::Sink {
        self.output
            .inner
            .get_or_insert_with(|| self.output.store.write(self.output.shape, self.output.room))
    }
}

/// The active store and the state retained by its worker across outputs.
pub(crate) struct WriterSessionService<'a, S: Tables> {
    /// Physical tables chosen for this worker.
    store: &'a mut S,
    /// Shape cache, temporary ownership and row selection buffer for this worker.
    state: &'a mut WorkerStorage<S::Table, S::Prepared>,
}

impl<'a, S: Tables> WriterSessionService<'a, S> {
    /// Bind the worker's store and its retained cache for the duration of this loan.
    pub(super) fn with(
        store: &'a mut S,
        state: &'a mut WorkerStorage<S::Table, S::Prepared>,
    ) -> Self {
        Self { store, state }
    }
}

impl<'a, S: Tables> From<(&'a mut S, &'a mut WorkerStorage<S::Table, S::Prepared>)>
    for WriterSessionService<'a, S>
{
    fn from((store, state): (&'a mut S, &'a mut WorkerStorage<S::Table, S::Prepared>)) -> Self {
        Self::with(store, state)
    }
}

impl<'a, S: Tables> WriterSessionServicePort<'a, S> for WriterSessionService<'a, S> {
    fn writer(self, node: PlanNodeId, room: RowCount) -> Result<S::Writer, OperatorFault> {
        let PreparedOutput { store, shape } = self.prepared_shape(node)?;
        Ok(store.write(shape, room))
    }
    fn temporary_writer(
        &mut self,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<S::Writer, OperatorFault> {
        let shape_slot = self.ensure_output_slot(slot, shape);
        let Some(prepared) = self.state.prepared_shapes.get(shape_slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        Ok(self.store.write(prepared, room))
    }
    fn empty_source(&mut self, node: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault> {
        let table = self
            .temporary_writer(WriterSlot::Output(node), shape, 0.into())?
            .finish();
        self.state.temporaries.push(table.clone());
        Ok(table)
    }
    fn ensure_output_slot(&mut self, writer: WriterSlot, shape: &Shape) -> PreparedShapeId {
        if let WriterSlot::Output(node) = writer
            && let Some(&slot) = self.state.prepared.get(&node)
        {
            return slot;
        }
        let columns = shape.as_ref();
        let slot = if let Some(&slot) = self.state.shape_index.get(columns) {
            slot
        } else {
            let slot = PreparedShapeId(self.state.prepared_shapes.len());
            self.state.prepared_shapes.push(self.store.prepare(shape));
            let _old = self
                .state
                .shape_index
                .insert(columns.to_vec().into_boxed_slice(), slot);
            slot
        };
        if let WriterSlot::Output(node) = writer {
            let _old = self.state.prepared.insert(node, slot);
        }
        slot
    }
    fn gather_keys(
        &mut self,
        shape: &Shape,
        read: &S::Reader<'_>,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<S::Table, OperatorFault> {
        let numbers = &mut self.state.numbers;
        numbers.clear();
        for key in keys {
            numbers.extend(read.find(column, key));
        }
        let columns = (0..usize::from(read.width()))
            .map(|index| u32::try_from(index).map(ColumnNumber::from))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let room = numbers.len().into();
        let mut writer = self.temporary_writer(WriterSlot::Source, shape, room)?;
        RowWriteServicePort::gather(
            &mut writer,
            read.gathered(&self.state.numbers, &columns),
            self.state.numbers.len().into(),
        );
        Ok(writer.finish())
    }
    fn gather_keys_ordered(
        &mut self,
        shape: &Shape,
        read: &S::Reader<'_>,
        column: ColumnNumber,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<S::Table, OperatorFault> {
        let numbers = &mut self.state.numbers;
        numbers.clear();
        for key in keys {
            if policy == NullKeyPolicy::SkipNull && u64::from(key) == u64::MAX {
                continue;
            }
            numbers.extend(read.find(column, key));
        }
        if numbers.len() > 1 {
            numbers.sort_unstable();
        }
        let columns = (0..usize::from(read.width()))
            .map(|index| u32::try_from(index).map(ColumnNumber::from))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let room = numbers.len().into();
        let mut writer = self.temporary_writer(WriterSlot::Source, shape, room)?;
        RowWriteServicePort::gather(
            &mut writer,
            read.gathered(&self.state.numbers, &columns),
            self.state.numbers.len().into(),
        );
        Ok(writer.finish())
    }
    fn prepared_shape(self, node: PlanNodeId) -> Result<PreparedOutput<'a, S>, OperatorFault> {
        let &slot = self
            .state
            .prepared
            .get(&node)
            .ok_or(OperatorFault::NotRun)?;
        let prepared = self
            .state
            .prepared_shapes
            .get(slot.0)
            .ok_or(OperatorFault::NotRun)?;
        Ok(PreparedOutput {
            store: self.store,
            shape: prepared,
        })
    }
}

impl<S: Tables> WriterStoreServicePort for S {
    type Session<'a>
        = WriterSessionService<'a, S>
    where
        Self: 'a;
    fn publish_output(
        &mut self,
        value: Option<Self::Table>,
    ) -> NodeTable<TableHandle<Self::Table>> {
        let Some(table) = value else {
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
        writer: Self::Writer,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault> {
        let table = writer.finish();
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
