//! Prepare each worker-local table shape and open its writer in the owning store.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::run::types::{FileBuffers, SourceSlot, WriterSlot};
use ryo_table::Tables;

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
    let Some(shape) = state
        .prepared
        .get(crate::prepare::concepts::demands::service::plan_index(node).0)
        .and_then(Option::as_ref)
    else {
        return Err(OperatorFault::NotRun);
    };
    Ok(state.store.write(shape, room))
}

/// Open a physical writer with the cached representation of this plan's input or output.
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
    let prepared = match slot {
        WriterSlot::Output(node) => {
            output_shape(&mut state.store, &mut state.prepared, node, shape)?
        }
        WriterSlot::Source(source) => state
            .sources
            .entry(source)
            .or_insert_with(|| state.store.prepare(shape)),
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

/// Resolve a node's schema once in the worker whose store writes that shape.
pub(crate) fn output_shape<'cache, S>(
    store: &mut S,
    prepared: &'cache mut Vec<Option<S::Prepared>>,
    node: PlanNodeId,
    shape: &ryo_table::Shape,
) -> Result<&'cache S::Prepared, OperatorFault>
where
    S: Tables,
{
    let index = crate::prepare::concepts::demands::service::plan_index(node).0;
    if prepared.len() <= index {
        prepared.resize_with(index + 1, || None);
    }
    let Some(slot) = prepared.get_mut(index) else {
        return Err(OperatorFault::NotRun);
    };
    Ok(slot.get_or_insert_with(|| store.prepare(shape)))
}
/// Gather a filtered input using its original source order and worker-owned shape.
pub(crate) fn gather_keys<S>(
    buffers: &mut FileBuffers<S>,
    source: SourceSlot,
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
    let mut writer = temporary_writer(buffers, WriterSlot::Source(source), shape, room)?;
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
