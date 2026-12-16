//! Prepare each worker-local table shape deduplicated by canonical `Shape` and open its writer.
use super::interface::WritersServicePort;
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort;
use crate::run::concepts::writers::schema::LazyWriter;
use crate::run::types::{PreparedShapeId, WorkerStorage, WriterSlot};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Ensure the underlying `S::Writer` inside `lazy` is open and return a mutable borrow to it.
#[inline]
fn open_lazy<'w, S>(lazy: &'w mut LazyWriter<'_, S>) -> &'w mut S::Writer
where
    S: Tables,
{
    let store = &mut *lazy.store;
    let shape = lazy.shape;
    let room = lazy.room;
    lazy.inner.get_or_insert_with(|| store.write(shape, room))
}

impl<Owner: ObservationServicePort> WritersServicePort for Owner {
    fn finish_lazy<S>(
        &self,
        lazy: LazyWriter<'_, S>,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Option<S::Table>, OperatorFault>
    where
        S: Tables,
    {
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::finish_lazy)).into(),
            || match (lazy.inner, outcome) {
                (Some(writer), Ok(())) => Ok(Some(writer.finish())),
                (Some(writer), Err(fault)) => {
                    let table = writer.finish();
                    lazy.store.release(table);
                    Err(fault)
                }
                (None, Ok(())) => Ok(None),
                (None, Err(fault)) => Err(fault),
            },
        )
    }
}

/// Finalize a [`LazyWriter`] into a concrete `S::Table`, opening an empty table only if required.
pub(crate) fn finish_lazy_table<S>(
    lazy: LazyWriter<'_, S>,
    outcome: Result<(), OperatorFault>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let store = lazy.store;
    let shape = lazy.shape;
    match (lazy.inner, outcome) {
        (Some(writer), Ok(())) => Ok(writer.finish()),
        (Some(writer), Err(fault)) => {
            let table = writer.finish();
            store.release(table);
            Err(fault)
        }
        (None, Ok(())) => Ok(store.write(shape, 0.into()).finish()),
        (None, Err(fault)) => Err(fault),
    }
}

impl<S: Tables> RowWriteServicePort for LazyWriter<'_, S> {
    #[inline]
    fn row(&mut self, cells: &[CellWord]) {
        TableWriteServicePort::row(open_lazy(self), cells);
    }

    #[inline]
    fn gather(
        &mut self,
        from: &impl TableColumnsServicePort,
        rows: &[RowNumber],
        columns: &[ColumnNumber],
    ) {
        if rows.is_empty() && self.inner.is_none() {
            return;
        }
        RowWriteServicePort::gather(open_lazy(self), from, rows, columns);
    }

    #[inline]
    fn append(&mut self, from: &impl TableColumnsServicePort) {
        if usize::from(from.rows()) == 0 && self.inner.is_none() {
            return;
        }
        RowWriteServicePort::append(open_lazy(self), from);
    }
}

impl<S: Tables> ProjectionWriterServicePort for LazyWriter<'_, S> {
    #[inline]
    fn projection(&mut self) -> &mut impl TableFillServicePort {
        open_lazy(self)
    }
}

impl<S: Tables> WriterStoreServicePort for S {
    fn writer(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        room: RowCount,
    ) -> Result<Self::Writer, OperatorFault> {
        let &slot = state.prepared.get(&node).ok_or(OperatorFault::NotRun)?;
        let Some(shape) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        Ok(self.write(shape, room))
    }
    fn temporary_writer(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<Self::Writer, OperatorFault> {
        let shape_slot = self.ensure_output_slot(state, slot, shape);
        let Some(prepared) = state.prepared_shapes.get(shape_slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        Ok(self.write(prepared, room))
    }
    fn empty_source(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        shape: &Shape,
    ) -> Result<Self::Table, OperatorFault> {
        let table = self
            .temporary_writer(state, WriterSlot::Output(node), shape, 0.into())?
            .finish();
        state.temporaries.push(table.clone());
        Ok(table)
    }
    fn ensure_output_slot(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        writer: WriterSlot,
        shape: &Shape,
    ) -> PreparedShapeId {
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
            state.prepared_shapes.push(self.prepare(shape));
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
    fn gather_keys(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        shape: &Shape,
        read: &Self::Reader<'_>,
        column: ColumnNumber,
        keys: Self::DistinctKeys,
    ) -> Result<Self::Table, OperatorFault> {
        let numbers = &mut state.numbers;
        numbers.clear();
        for key in keys {
            numbers.extend(read.find(column, key));
        }
        let columns = (0..usize::from(read.width()))
            .map(|index| u32::try_from(index).map(ColumnNumber::from))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let room = numbers.len().into();
        let mut writer = self.temporary_writer(state, WriterSlot::Source, shape, room)?;
        RowWriteServicePort::gather(&mut writer, read, &state.numbers, &columns);
        Ok(writer.finish())
    }
    fn gather_keys_ordered(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        shape: &Shape,
        read: &Self::Reader<'_>,
        column: ColumnNumber,
        keys: Self::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<Self::Table, OperatorFault> {
        let numbers = &mut state.numbers;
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
        let mut writer = self.temporary_writer(state, WriterSlot::Source, shape, room)?;
        RowWriteServicePort::gather(&mut writer, read, &state.numbers, &columns);
        Ok(writer.finish())
    }
    fn lazy_writer_from<'a>(
        &'a mut self,
        shape: &'a Self::Prepared,
        room: RowCount,
    ) -> LazyWriter<'a, Self> {
        LazyWriter {
            store: self,
            shape,
            room,
            inner: None,
        }
    }
    fn lazy_writer<'a>(
        &'a mut self,
        state: &'a WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        room: RowCount,
    ) -> Result<LazyWriter<'a, Self>, OperatorFault> {
        let &slot = state.prepared.get(&node).ok_or(OperatorFault::NotRun)?;
        let Some(shape) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        Ok(self.lazy_writer_from(shape, room))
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
