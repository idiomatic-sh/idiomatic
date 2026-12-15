//! Prepare each worker-local table shape deduplicated by canonical `Shape` and open its writer.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::writers::schema::LazyWriter;
use crate::run::types::{FileBuffers, PreparedShapeId, WorkerStorage, WriterSlot};
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Deduplicate `shape` into `state.prepared_shapes`, calling `store.prepare` at most once per unique schema.
fn ensure_shape<S>(
    store: &mut S,
    prepared_shapes: &mut Vec<S::Prepared>,
    shape_index: &mut rustc_hash::FxHashMap<
        Box<[ryo_table::table::types::ShapeColumn]>,
        PreparedShapeId,
    >,
    shape: &ryo_table::table::schema::Shape,
) -> PreparedShapeId
where
    S: Tables,
{
    let cols = shape.as_ref();
    if let Some(&slot) = shape_index.get(cols) {
        return slot;
    }
    let slot = PreparedShapeId(prepared_shapes.len());
    prepared_shapes.push(store.prepare(shape));
    let _old = shape_index.insert(cols.to_vec().into_boxed_slice(), slot);
    slot
}

/// Open the store writer for a bound node's output columns.
pub(crate) fn writer<S>(
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    room: ryo_table::table::types::RowCount,
) -> Result<S::Writer, OperatorFault>
where
    S: Tables,
{
    let state = buffers.as_mut();
    let &slot = state.prepared.get(&node).ok_or(OperatorFault::NotRun)?;
    let Some(shape) = state.prepared_shapes.get(slot.0) else {
        return Err(OperatorFault::NotRun);
    };
    Ok(state.store.write(shape, room))
}

/// Open a physical writer with the deduplicated cached representation of this plan's input or output.
pub(crate) fn temporary_writer<S>(
    buffers: &mut FileBuffers<S>,
    slot: WriterSlot,
    shape: &ryo_table::table::schema::Shape,
    room: ryo_table::table::types::RowCount,
) -> Result<S::Writer, OperatorFault>
where
    S: Tables,
{
    let state = buffers.as_mut();
    let shape_slot = match slot {
        WriterSlot::Output(node) => ensure_output_slot(state, node, shape),
        WriterSlot::Source => ensure_shape(
            &mut state.store,
            &mut state.prepared_shapes,
            &mut state.shape_index,
            shape,
        ),
    };
    let Some(prepared) = state.prepared_shapes.get(shape_slot.0) else {
        return Err(OperatorFault::NotRun);
    };
    Ok(state.store.write(prepared, room))
}

/// Supply a correctly shaped empty input and reclaim it after the consuming kernel returns.
pub(crate) fn empty_source<S>(
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    shape: &ryo_table::table::schema::Shape,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let table = temporary_writer(buffers, WriterSlot::Output(node), shape, 0.into())?.finish();
    buffers.as_mut().temporaries.push(table.clone());
    Ok(table)
}

/// Ensure `node` maps to its deduplicated `PreparedShapeId` in `state`.
pub(crate) fn ensure_output_slot<S>(
    state: &mut WorkerStorage<S>,
    node: PlanNodeId,
    shape: &ryo_table::table::schema::Shape,
) -> PreparedShapeId
where
    S: Tables,
{
    if let Some(&slot) = state.prepared.get(&node) {
        return slot;
    }
    let slot = ensure_shape(
        &mut state.store,
        &mut state.prepared_shapes,
        &mut state.shape_index,
        shape,
    );
    let _old = state.prepared.insert(node, slot);
    slot
}

/// Gather a filtered input using its original source order and worker-owned deduplicated shape.
pub(crate) fn gather_keys<S>(
    buffers: &mut FileBuffers<S>,
    shape: &ryo_table::table::schema::Shape,
    read: &impl ryo_table::table_read::interface::TableReadServicePort,
    column: ryo_table::table::schema::ColumnNumber,
    keys: S::DistinctKeys,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let numbers = &mut buffers.as_mut().numbers;
    numbers.clear();
    for key in keys {
        numbers.extend(read.find(column, key));
    }
    let columns = (0..usize::from(read.width()))
        .map(|index| u32::try_from(index).map(ryo_table::table::schema::ColumnNumber::from))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    let room = numbers.len().into();
    let mut writer = temporary_writer(buffers, WriterSlot::Source, shape, room)?;
    crate::operator_catalog::concepts::columns::interface::RowWrite::gather(
        &mut writer,
        read,
        &buffers.as_ref().numbers,
        &columns,
    );
    Ok(writer.finish())
}

/// Gather a filtered input matching `keys` in original source row order, optionally skipping `NULL`.
pub(crate) fn gather_keys_ordered<S>(
    buffers: &mut FileBuffers<S>,
    shape: &ryo_table::table::schema::Shape,
    read: &impl ryo_table::table_read::interface::TableReadServicePort,
    column: ryo_table::table::schema::ColumnNumber,
    keys: S::DistinctKeys,
    policy: crate::kernels::concepts::keyed::schema::NullKeyPolicy,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let numbers = &mut buffers.as_mut().numbers;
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
        .map(|index| u32::try_from(index).map(ryo_table::table::schema::ColumnNumber::from))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    let room = numbers.len().into();
    let mut writer = temporary_writer(buffers, WriterSlot::Source, shape, room)?;
    crate::operator_catalog::concepts::columns::interface::RowWrite::gather(
        &mut writer,
        read,
        &buffers.as_ref().numbers,
        &columns,
    );
    Ok(writer.finish())
}

/// Construct a [`LazyWriter`] directly from disjoint store and prepared-shape borrows.
pub(crate) fn lazy_writer_from<'a, S>(
    store: &'a mut S,
    shape: &'a S::Prepared,
    room: ryo_table::table::types::RowCount,
) -> LazyWriter<'a, S>
where
    S: Tables,
{
    LazyWriter {
        store,
        shape,
        room,
        inner: None,
    }
}

/// Open a [`LazyWriter`] for a bound node's prepared output columns.
pub(crate) fn lazy_writer<S>(
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    room: ryo_table::table::types::RowCount,
) -> Result<LazyWriter<'_, S>, OperatorFault>
where
    S: Tables,
{
    let state = buffers.as_mut();
    let &slot = state.prepared.get(&node).ok_or(OperatorFault::NotRun)?;
    let Some(shape) = state.prepared_shapes.get(slot.0) else {
        return Err(OperatorFault::NotRun);
    };
    Ok(lazy_writer_from(&mut state.store, shape, room))
}

/// Ensure the underlying `S::Writer` inside `lazy` is open and return a mutable borrow to it.
#[inline]
pub(crate) fn open_lazy<'w, S>(lazy: &'w mut LazyWriter<'_, S>) -> &'w mut S::Writer
where
    S: Tables,
{
    let store = &mut *lazy.store;
    let shape = lazy.shape;
    let room = lazy.room;
    lazy.inner.get_or_insert_with(|| store.write(shape, room))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::LazyOutput for Owner
{
    fn finish_lazy<S>(
        &self,
        lazy: LazyWriter<'_, S>,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Option<S::Table>, OperatorFault>
    where
        S: Tables,
    {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::finish_lazy)).into(),
            || {
                use ryo_table::table_write::interface::TableWriteServicePort as _;
                match (lazy.inner, outcome) {
                    (Some(writer), Ok(())) => Ok(Some(writer.finish())),
                    (Some(writer), Err(fault)) => {
                        let table = writer.finish();
                        lazy.store.release(table);
                        Err(fault)
                    }
                    (None, Ok(())) => Ok(None),
                    (None, Err(fault)) => Err(fault),
                }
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
    use ryo_table::table_write::interface::TableWriteServicePort as _;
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

impl<S: Tables> crate::operator_catalog::concepts::columns::interface::RowWrite
    for LazyWriter<'_, S>
{
    #[inline]
    fn row(&mut self, cells: &[ryo_table::table::types::CellWord]) {
        ryo_table::table_write::interface::TableWriteServicePort::row(open_lazy(self), cells);
    }

    #[inline]
    fn gather(
        &mut self,
        from: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        rows: &[ryo_table::table::types::RowNumber],
        columns: &[ryo_table::table::schema::ColumnNumber],
    ) {
        if rows.is_empty() && self.inner.is_none() {
            return;
        }
        crate::operator_catalog::concepts::columns::interface::RowWrite::gather(
            open_lazy(self),
            from,
            rows,
            columns,
        );
    }

    #[inline]
    fn append(&mut self, from: &impl ryo_table::table_columns::interface::TableColumnsServicePort) {
        if usize::from(from.rows()) == 0 && self.inner.is_none() {
            return;
        }
        crate::operator_catalog::concepts::columns::interface::RowWrite::append(
            open_lazy(self),
            from,
        );
    }
}

/// Return a partial table to its writer's store when the operation refused it.
pub(crate) fn finish<S>(
    store: &mut S,
    writer: S::Writer,
    outcome: Result<(), OperatorFault>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    let table = writer.finish();
    match outcome {
        Ok(()) => Ok(table),
        Err(fault) => {
            store.release(table);
            Err(fault)
        }
    }
}
