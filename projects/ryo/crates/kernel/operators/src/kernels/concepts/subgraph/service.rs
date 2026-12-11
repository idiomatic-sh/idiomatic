//! Runtime lookup and slot-vacancy checks for precomputed closed partition-keyed subgraphs.
use super::schema::{PartitionEntry, SlotAvailability};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::concepts::subgraph::service::SHARED_PROBE_MAX_DRIVER_ROWS;
use crate::prepare::types::{Consumers, PartitionTarget, PreparedProgram};
use crate::run::types::{FileBuffers, NodeRows, RunPhase};
use ryo_table::{ColumnNumber, Tables};

/// Check that every node in `nodes` maps to a vacant physical frame slot so no live data is evicted.
pub(crate) fn subgraph_slots_availability<S>(
    buffers: &FileBuffers<S>,
    nodes: &[PlanNodeId],
) -> SlotAvailability
where
    S: Tables,
{
    let state = buffers.as_ref();
    for &node in nodes {
        let slot = crate::run::concepts::inputs::service::frame_slot_of(
            &state.coloring,
            &state.protected,
            node,
        );
        let slot_idx = usize::try_from(slot.0).unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get(slot_idx)
            && !matches!(entry.value, crate::run::types::NodeTable::Absent)
        {
            return SlotAvailability::Occupied;
        }
    }
    SlotAvailability::Vacant
}

/// Look up a precomputed closed partition-keyed subgraph entry and verify runtime slot vacancy.
pub(crate) fn lookup_partition_subgraph_entry<'a, S>(
    program: &'a PreparedProgram,
    buffers: &FileBuffers<S>,
    phase: &RunPhase<'_>,
    target_id: PlanNodeId,
    target_col: ColumnNumber,
    driver_rows: ryo_table::RowCount,
) -> Option<PartitionEntry<'a>>
where
    S: Tables,
{
    if !matches!(phase, RunPhase::File(_)) {
        return None;
    }
    let static_entry = program.as_ref().partition_subgraphs.get(&PartitionTarget {
        node: target_id,
        column: target_col,
    })?;
    let nodes = &program.as_ref().nodes;
    let target_node = nodes.get(plan_index(target_id).0)?;
    if target_node.consumers == Consumers::Shared
        && usize::from(driver_rows) > SHARED_PROBE_MAX_DRIVER_ROWS
    {
        return None;
    }
    let state = buffers.as_ref();
    for &id in &static_entry.subgraph_nodes {
        if state.protected.contains(&id)
            || !matches!(crate::run::service::rows(buffers, id), NodeRows::Absent)
        {
            return None;
        }
    }
    if subgraph_slots_availability(buffers, &static_entry.subgraph_nodes)
        != SlotAvailability::Vacant
    {
        return None;
    }
    let entry_node = nodes.get(plan_index(static_entry.entry_id).0)?;
    let OperatorCall::Select(entry_args) = &entry_node.call else {
        return None;
    };
    Some(PartitionEntry {
        entry_id: static_entry.entry_id,
        entry_node,
        entry_args,
        keyed_source: static_entry.keyed_source,
        keyed_col: static_entry.keyed_col,
        external_nodes: &static_entry.external_nodes,
        subgraph_nodes: &static_entry.subgraph_nodes,
    })
}
