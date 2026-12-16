//! Runtime lookup and slot-vacancy checks for precomputed closed partition-keyed subgraphs.
use super::interface::PartitionBindingServicePort;
use super::schema::{PartitionEntry, PartitionLookup, SlotAvailability};
use crate::kernels::concepts::partition_filter::interface::PartitionFilterServicePort;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::constants::SHARED_PROBE_MAX_DRIVER_ROWS;

use crate::prepare::types::{Consumers, PartitionTarget, PreparedProgram};
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::FrameSlot;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunPhase};
use crate::steps::types::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Worker-owned partition policy.
#[derive(Clone)]
pub(super) struct PartitionBindingService<I> {
    /// Recorder supplied by the caller.
    kit: I,
}

impl<I: Instruments> PartitionBindingService<I> {
    /// Retain the recorder across files.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> PartitionBindingServicePort for PartitionBindingService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Probe<'a, S>
        = PartitionProbeService<'a, Self, S>
    where
        Self: 'a,
        S: Tables + 'a;
    type Filter<'a, S>
        = PartitionFilterService<'a, Self, S>
    where
        Self: 'a,
        S: Tables + 'a;
}

/// The probe stage borrows only the current frame and recorder.
pub(super) struct PartitionProbeService<'a, W: PartitionBindingServicePort, S: Tables> {
    /// Recorder shared by both stages.
    kit: &'a W::Kit,
    /// Frame borrowed for one operation.
    buffers: &'a FileBuffers<S>,
}
impl<'a, I: Instruments, W: PartitionBindingServicePort<Kit = I>, S: Tables>
    PartitionProbeService<'a, W, S>
{
    /// Borrow the selected worker state.
    pub(super) const fn new(kit: &'a I, buffers: &'a FileBuffers<S>) -> Self {
        Self { kit, buffers }
    }
}
impl<'a, W: PartitionBindingServicePort, S: Tables> From<(&'a W, &'a FileBuffers<S>)>
    for PartitionProbeService<'a, W, S>
{
    fn from((owner, buffers): (&'a W, &'a FileBuffers<S>)) -> Self {
        Self::new(owner.observer(), buffers)
    }
}

/// The filter stage borrows only the current frame and recorder.
pub(super) struct PartitionFilterService<'a, W: PartitionBindingServicePort, S: Tables> {
    /// Recorder shared by both stages.
    kit: &'a W::Kit,
    /// Frame borrowed for one operation.
    buffers: &'a mut FileBuffers<S>,
}
impl<'a, I: Instruments, W: PartitionBindingServicePort<Kit = I>, S: Tables>
    PartitionFilterService<'a, W, S>
{
    /// Borrow the selected worker state.
    pub(super) const fn new(kit: &'a I, buffers: &'a mut FileBuffers<S>) -> Self {
        Self { kit, buffers }
    }
}
impl<'a, W: PartitionBindingServicePort, S: Tables> From<(&'a W, &'a mut FileBuffers<S>)>
    for PartitionFilterService<'a, W, S>
{
    fn from((owner, buffers): (&'a W, &'a mut FileBuffers<S>)) -> Self {
        Self::new(owner.observer(), buffers)
    }
}

impl<I: Instruments, S: Tables> PartitionProbeServicePort
    for PartitionProbeService<'_, PartitionBindingService<I>, S>
{
    fn slots(&self, nodes: &[PlanNodeId]) -> SlotAvailability {
        self.kit
            .measure_leaf(concat!(module_path!(), stringify!(::slots)).into(), || {
                let buffers = self.buffers;
                let state = &buffers.scratch;
                for &node in nodes {
                    let slot = FrameSlot::from((&state.coloring, &state.protected, node));
                    let slot_idx = usize::try_from(slot.0).unwrap_or(usize::MAX);
                    if let Some(entry) = state.frame.get(slot_idx)
                        && !matches!(entry.value, NodeTable::Absent)
                    {
                        return SlotAvailability::Occupied;
                    }
                }
                SlotAvailability::Vacant
            })
    }
    fn lookup<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> PartitionLookup<'a> {
        self.kit
            .measure_leaf(concat!(module_path!(), stringify!(::lookup)).into(), || {
                let buffers = self.buffers;
                if !matches!(phase, RunPhase::File(_)) {
                    return PartitionLookup::Unavailable;
                }
                let Some(static_entry) =
                    program.as_ref().partition_subgraphs.get(&PartitionTarget {
                        node: target_id,
                        column: target_col,
                    })
                else {
                    return PartitionLookup::Unavailable;
                };
                let nodes = &program.as_ref().nodes;
                let Some(target_node) = nodes.get(NodeAddress::from(target_id).0) else {
                    return PartitionLookup::Unavailable;
                };
                if target_node.consumers == Consumers::Shared
                    && usize::from(driver_rows) > SHARED_PROBE_MAX_DRIVER_ROWS
                {
                    return PartitionLookup::Unavailable;
                }
                let state = &buffers.scratch;
                for &id in &static_entry.subgraph_nodes {
                    if state.protected.contains(&id)
                        || !matches!(buffers.rows(id), NodeRows::Absent)
                    {
                        return PartitionLookup::Unavailable;
                    }
                }
                if self.slots(&static_entry.subgraph_nodes) != SlotAvailability::Vacant {
                    return PartitionLookup::Unavailable;
                }
                let Some(entry_node) = nodes.get(NodeAddress::from(static_entry.entry_id).0) else {
                    return PartitionLookup::Unavailable;
                };
                let OperatorCall::Select(entry_args) = &entry_node.call else {
                    return PartitionLookup::Unavailable;
                };
                PartitionLookup::Ready(PartitionEntry {
                    entry_id: static_entry.entry_id,
                    entry_node,
                    entry_args,
                    keyed_source: static_entry.keyed_source,
                    keyed_col: static_entry.keyed_col,
                    external_nodes: &static_entry.external_nodes,
                    subgraph_nodes: &static_entry.subgraph_nodes,
                })
            })
    }
}

impl<I: Instruments, S: Tables> PartitionFilterServicePort<S>
    for PartitionFilterService<'_, PartitionBindingService<I>, S>
{
    fn restrict_source(
        &mut self,
        entry: &PartitionEntry<'_>,
        source: &S::Reader<'_>,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        let kit = self.kit;
        let buffers = &mut *self.buffers;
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
