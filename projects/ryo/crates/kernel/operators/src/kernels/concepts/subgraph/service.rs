//! Runtime lookup and slot-vacancy checks for precomputed closed partition-keyed subgraphs.
use super::interface::SubgraphServicePort;
use super::schema::{PartitionEntry, SlotAvailability};
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service as demands;
use crate::prepare::concepts::subgraph::service::SHARED_PROBE_MAX_DRIVER_ROWS;
use crate::prepare::types::{Consumers, PartitionTarget, PreparedProgram};
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunPhase};
use crate::steps::types::PlanNodeId;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::{Instruments as _, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowCount;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Check that every node in `nodes` maps to a vacant physical frame slot so no live data is evicted.
pub(crate) fn subgraph_slots_availability<S>(
    buffers: &FileBuffers<S>,
    nodes: &[PlanNodeId],
) -> SlotAvailability
where
    S: Tables,
{
    let state = &buffers.scratch;
    for &node in nodes {
        let slot = crate::run::concepts::inputs::service::frame_slot_of(
            &state.coloring,
            &state.protected,
            node,
        );
        let slot_idx = usize::try_from(slot.0).unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get(slot_idx)
            && !matches!(entry.value, NodeTable::Absent)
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
    driver_rows: RowCount,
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
    let target_node = nodes.get(demands::plan_index(target_id).0)?;
    if target_node.consumers == Consumers::Shared
        && usize::from(driver_rows) > SHARED_PROBE_MAX_DRIVER_ROWS
    {
        return None;
    }
    let state = &buffers.scratch;
    for &id in &static_entry.subgraph_nodes {
        if state.protected.contains(&id) || !matches!(buffers.rows(id), NodeRows::Absent) {
            return None;
        }
    }
    if subgraph_slots_availability(buffers, &static_entry.subgraph_nodes)
        != SlotAvailability::Vacant
    {
        return None;
    }
    let entry_node = nodes.get(demands::plan_index(static_entry.entry_id).0)?;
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

impl<Owner: ObservationServicePort> SubgraphServicePort for Owner {
    fn restrict_source<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        entry: &PartitionEntry<'_>,
        source: &impl TableReadServicePort,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault>
    where
        S: Tables,
    {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::restrict_source)).into();
        let start = kit.enter(point);
        let source_rows = usize::from(source.rows());
        let mut selected_rows = 0_usize;
        let result = (|| {
            if source_rows != 0
                && (source_rows < 128 || keys.len().saturating_mul(2) >= source_rows)
            {
                return Ok(NodeTable::Absent);
            }
            let shape = entry
                .entry_node
                .source_shapes
                .get(usize::from(entry.keyed_source))
                .ok_or(OperatorFault::MissingInput)?;
            let selected = buffers.store.gather_keys_ordered(
                &mut buffers.scratch,
                shape,
                source,
                entry.keyed_col,
                keys,
                policy,
            )?;
            selected_rows = usize::from(buffers.store.read(&selected).rows());
            if selected_rows == 0 {
                buffers.store.release(selected);
                return Ok(NodeTable::Empty);
            }
            Ok(NodeTable::Materialized(selected))
        })();
        let outcome = match &result {
            Ok(NodeTable::Absent) => stringify!(Skipped),
            Ok(NodeTable::Empty) => stringify!(Empty),
            Ok(NodeTable::Materialized(_)) => stringify!(Selected),
            Err(_fault) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(
            start,
            &[
                MeasurementCount {
                    name: crate::run::constants::ROWS_IN.into(),
                    value: u64::try_from(source_rows).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: crate::run::constants::ROWS_OUT.into(),
                    value: u64::try_from(selected_rows).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        result
    }
}
