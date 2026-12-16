//! Runtime lookup and slot-vacancy checks for precomputed closed partition-keyed subgraphs.
use super::interface::PartitionBindingServicePort;
use super::schema::{PartitionEntry, PartitionLookup, SlotAvailability};
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::partition_filter::interface::PartitionFilterServicePort;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::constants::SHARED_PROBE_MAX_DRIVER_ROWS;

use crate::prepare::types::{Consumers, PartitionTarget, PreparedProgram};
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::FrameSlot;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunPhase};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Worker-owned partition policy.
#[derive(Clone)]
pub(super) struct PartitionBindingService<I, Y, Buffers = ()> {
    /// Recorder supplied by the caller.
    kit: I,
    /// Policy for prepared outputs on this worker.
    writers: Y,
    /// Shared for probes and exclusive for filters on a live file.
    buffers: Buffers,
}

impl<I, Y> AsRef<Y> for PartitionBindingService<I, Y> {
    fn as_ref(&self) -> &Y {
        &self.writers
    }
}
impl<I: Instruments, Y: WritersServicePort> PartitionBindingService<I, Y> {
    /// Retain the recorder across files.
    pub(super) const fn new(kit: I, writers: Y) -> Self {
        Self {
            kit,
            writers,
            buffers: (),
        }
    }
}

impl<I: Instruments, Y: WritersServicePort> PartitionBindingServicePort
    for PartitionBindingService<I, Y>
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Probe<'a, S>
        = PartitionBindingService<&'a I, &'a Y, &'a FileBuffers<S>>
    where
        Self: 'a,
        S: Tables + 'a;
    type Filter<'a, S>
        = PartitionBindingService<&'a I, &'a Y, FrameLoan<&'a mut FileBuffers<S>>>
    where
        Self: 'a,
        S: Tables + 'a;
}

impl<'a, Y: WritersServicePort, W: PartitionBindingServicePort + AsRef<Y>, S: Tables>
    From<(&'a W, &'a FileBuffers<S>)>
    for PartitionBindingService<&'a W::Kit, &'a Y, &'a FileBuffers<S>>
{
    fn from((owner, buffers): (&'a W, &'a FileBuffers<S>)) -> Self {
        Self {
            kit: owner.observer(),
            writers: owner.as_ref(),
            buffers,
        }
    }
}
impl<'a, Y: WritersServicePort, W: PartitionBindingServicePort + AsRef<Y>, S: Tables>
    From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>)>
    for PartitionBindingService<&'a W::Kit, &'a Y, FrameLoan<&'a mut FileBuffers<S>>>
{
    fn from((owner, buffers): (&'a W, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        Self {
            kit: owner.observer(),
            writers: owner.as_ref(),
            buffers,
        }
    }
}

impl<I: Instruments, Y: WritersServicePort, S: Tables> PartitionProbeServicePort
    for PartitionBindingService<&I, &Y, &FileBuffers<S>>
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
                        || !matches!(NodeRows::from((buffers, id)), NodeRows::Absent)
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

impl<I: Instruments, Y: WritersServicePort, S: Tables> PartitionFilterServicePort<S>
    for PartitionBindingService<&I, &Y, FrameLoan<&mut FileBuffers<S>>>
{
    fn restrict_source(
        &mut self,
        entry: &PartitionEntry<'_>,
        source: &S::Reader<'_>,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        let kit = self.kit;
        let buffers = &mut *self.buffers.0;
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
            let selected = Y::Session::from((self.writers, FrameLoan(&mut *buffers)))
                .gather_keys_ordered(shape, source, entry.keyed_col, keys, policy)?;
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
