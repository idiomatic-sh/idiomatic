//! Prepare each worker-local table shape deduplicated by canonical `Shape` and open its writer.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::run::types::{FileBuffers, PreparedShapeId, WorkerStorage, WriterSlot};
use ryo_table::Tables;

/// Deduplicate `shape` into `state.prepared_shapes`, calling `store.prepare` at most once per unique schema.
fn ensure_shape<S>(
    store: &mut S,
    prepared_shapes: &mut Vec<S::Prepared>,
    shape_index: &mut rustc_hash::FxHashMap<Box<[ryo_table::ShapeColumn]>, PreparedShapeId>,
    shape: &ryo_table::Shape,
) -> PreparedShapeId
where
    S: Tables,
{
    let cols = ryo_table::table::service::columns(shape);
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
    room: ryo_table::RowCount,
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
    shape: &ryo_table::Shape,
    room: ryo_table::RowCount,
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
    shape: &ryo_table::Shape,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::TableWrite as _;
    let table = temporary_writer(buffers, WriterSlot::Output(node), shape, 0.into())?.finish();
    buffers.as_mut().temporaries.push(table.clone());
    Ok(table)
}

/// Ensure `node` maps to its deduplicated `PreparedShapeId` in `state`.
pub(crate) fn ensure_output_slot<S>(
    state: &mut WorkerStorage<S>,
    node: PlanNodeId,
    shape: &ryo_table::Shape,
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
    shape: &ryo_table::Shape,
    read: &impl ryo_table::TableRead,
    column: ryo_table::ColumnNumber,
    keys: S::DistinctKeys,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::TableWrite as _;
    let numbers = &mut buffers.as_mut().numbers;
    numbers.clear();
    for key in keys {
        numbers.extend_from_slice(read.rows_of(column, key).0);
    }
    let columns = (0..usize::from(read.width()))
        .map(|index| u32::try_from(index).map(ryo_table::ColumnNumber::from))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    let room = numbers.len().into();
    let mut writer = temporary_writer(buffers, WriterSlot::Source, shape, room)?;
    writer.gather(read, &buffers.as_ref().numbers, &columns);
    Ok(writer.finish())
}

/// Gather a filtered input matching `keys` in original source row order, optionally skipping `NULL`.
pub(crate) fn gather_keys_ordered<S>(
    buffers: &mut FileBuffers<S>,
    shape: &ryo_table::Shape,
    read: &impl ryo_table::TableRead,
    column: ryo_table::ColumnNumber,
    keys: S::DistinctKeys,
    policy: crate::kernels::concepts::keyed::schema::NullKeyPolicy,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
    use ryo_table::TableWrite as _;
    let numbers = &mut buffers.as_mut().numbers;
    numbers.clear();
    for key in keys {
        if policy == NullKeyPolicy::SkipNull && u64::from(key) == u64::MAX {
            continue;
        }
        numbers.extend_from_slice(read.rows_of(column, key).0);
    }
    if numbers.len() > 1 {
        numbers.sort_unstable();
    }
    let columns = (0..usize::from(read.width()))
        .map(|index| u32::try_from(index).map(ryo_table::ColumnNumber::from))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    let room = numbers.len().into();
    let mut writer = temporary_writer(buffers, WriterSlot::Source, shape, room)?;
    writer.gather(read, &buffers.as_ref().numbers, &columns);
    Ok(writer.finish())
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
    use ryo_table::TableWrite as _;
    let table = writer.finish();
    match outcome {
        Ok(()) => Ok(table),
        Err(fault) => {
            store.release(table);
            Err(fault)
        }
    }
}
