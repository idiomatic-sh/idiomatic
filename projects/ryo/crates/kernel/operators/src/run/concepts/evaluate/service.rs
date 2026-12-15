//! Worker recipe caching and installation of completed results.
use super::interface::EvaluateServicePort;
use crate::kernels::concepts::recipe::types::{BoundOperation, PreparedStep, RecipeScope};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::concepts::inputs::service as inputs;
use crate::run::types::{
    FileBuffers, FrameColoring, NodeTable, RunPhase, SlotReplacement, TableHandle, WriterSlot,
};
use crate::run::types::{FrameSlot, FrameSlotEntry, OperatorsPoint, SlotDirty};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Own the recorder that observes frame and constant replacement.
pub(super) struct EvaluateService<I> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
}
impl<I: Instruments> EvaluateService<I> {
    /// Keep the same observer for constant and file-frame writes.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> EvaluateServicePort for EvaluateService<I> {
    fn install<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<S::Table>>,
        scope: StepScope,
    ) where
        S: Tables,
    {
        let kit = &self.instruments;
        let point = OperatorsPoint::Install.into();
        let start = kit.enter(point);

        let state = &mut buffers.scratch;
        let overwritten = match scope {
            StepScope::CrossFile => {
                replace_constant(&mut buffers.store, &mut state.constants, node, value)
            }
            StepScope::PerFile => {
                #[cfg(debug_assertions)]
                if matches!(state.coloring, FrameColoring::Colored(_)) {
                    debug_assert!(
                        !state.released_nodes.contains(&node),
                        "writing PlanNodeId({node:?}) after static release in same file"
                    );
                }
                let slot = inputs::frame_slot_of(&state.coloring, &state.protected, node);
                replace_frame(
                    &mut buffers.store,
                    &mut state.frame,
                    &mut state.frame_dirty,
                    slot,
                    node,
                    value,
                )
            }
        };
        if overwritten == SlotReplacement::Overwritten {
            inputs::clear_known(&mut state.known, &mut state.known_epoch);
        }
        kit.outcome(point, overwritten.into());
        kit.leave(start, &[]);
    }
}

/// Look up the bound node metadata for `node`.
pub(crate) fn bound_node(
    program: &PreparedProgram,
    node: PlanNodeId,
) -> Result<&BoundNode, OperatorFault> {
    let Ok(ordinal) = usize::try_from(u32::from(node)) else {
        return Err(OperatorFault::MissingInput);
    };
    let Some(bound) = program.as_ref().nodes.get(ordinal) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(bound)
}

/// Determine the storage lifetime of a bound node in the current phase.
pub(crate) fn node_lifetime(bound: &BoundNode, phase: &RunPhase<'_>) -> StepScope {
    match phase {
        RunPhase::File(_) => bound.lifetime,
        RunPhase::AfterLastFile(_) => StepScope::CrossFile,
    }
}

/// Return a cached shared or worker-local step recipe if already prepared, ensuring the output shape exists.
pub(crate) fn cached_recipe<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
    node: &BoundNode,
) -> Option<Arc<PreparedStep>>
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    let ordinal = crate::prepare::concepts::demands::service::plan_index(id).0;
    let found = if let Some(shared) = &node.binding
        && shared.as_ref().as_ref().scope == RecipeScope::Graph
    {
        Some(Arc::clone(shared))
    } else {
        state
            .steps
            .get(ordinal)
            .and_then(Option::as_ref)
            .map(Arc::clone)
    };
    if found.is_some() {
        let _slot = crate::run::concepts::writers::service::ensure_output_slot(
            &mut buffers.store,
            state,
            WriterSlot::Output(id),
            &node.shape,
        );
    }
    found
}

/// Store a freshly prepared worker-local step recipe and ensure its output shape is prepared.
pub(crate) fn store_recipe<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
    node: &BoundNode,
    mut step: PreparedStep,
) -> Result<Arc<PreparedStep>, OperatorFault>
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    let ordinal = crate::prepare::concepts::demands::service::plan_index(id).0;
    if let BoundOperation::Select(selection) = &mut step.as_mut().data {
        crate::operator_catalog::concepts::select_execution::service::retain_answers(
            selection,
            &mut state.answers,
        );
    }
    if state.steps.len() <= ordinal {
        state.steps.resize_with(ordinal + 1, || None);
    }
    let Some(slot) = state.steps.get_mut(ordinal) else {
        return Err(OperatorFault::NotRun);
    };
    let bound = Arc::new(step);
    *slot = Some(Arc::clone(&bound));
    let _slot = crate::run::concepts::writers::service::ensure_output_slot(
        &mut buffers.store,
        state,
        WriterSlot::Output(id),
        &node.shape,
    );
    Ok(bound)
}

/// Count rows produced by an evaluation output before publishing it into the frame.
pub(crate) fn output_rows<S>(
    buffers: &FileBuffers<S>,
    output: &NodeTable<TableHandle<S::Table>>,
) -> RowCount
where
    S: Tables,
{
    match output {
        NodeTable::Materialized(value) => buffers.store.read(value.as_ref()).rows(),
        NodeTable::Absent | NodeTable::Empty => 0.into(),
    }
}

/// Release temporary tables accumulated since `mark`.
pub(crate) fn release_temporaries<S>(buffers: &mut FileBuffers<S>, mark: Count)
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    for owned in state.temporaries.drain(usize::from(mark)..) {
        buffers.store.release(owned);
    }
}

/// Replace one file-local frame entry at physical `slot` and record it in `dirty` at most once per file.
pub(in crate::run) fn replace_frame<S>(
    store: &mut S,
    frame: &mut Vec<FrameSlotEntry<S::Table>>,
    dirty: &mut Vec<FrameSlot>,
    slot: FrameSlot,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) -> SlotReplacement
where
    S: Tables,
{
    let is_present = !matches!(value, NodeTable::Absent);
    let slot_idx = usize::try_from(slot.0).unwrap_or(usize::MAX);
    if let Some(entry) = frame.get_mut(slot_idx) {
        let was_absent = matches!(entry.value, NodeTable::Absent);
        let same_owner_present = !was_absent && entry.owner == node;
        if let NodeTable::Materialized(TableHandle::Owned(old)) =
            std::mem::replace(&mut entry.value, value)
        {
            store.release(old);
        }
        entry.owner = if is_present {
            node
        } else {
            PlanNodeId::from(u32::MAX)
        };
        if is_present && entry.dirty == SlotDirty::Clean {
            entry.dirty = SlotDirty::Queued;
            dirty.push(slot);
        }
        if same_owner_present {
            SlotReplacement::Overwritten
        } else {
            SlotReplacement::FirstWrite
        }
    } else {
        frame.resize_with(slot_idx, inputs::absent_slot_entry);
        frame.push(FrameSlotEntry {
            owner: if is_present {
                node
            } else {
                PlanNodeId::from(u32::MAX)
            },
            value,
            dirty: if is_present {
                SlotDirty::Queued
            } else {
                SlotDirty::Clean
            },
        });
        if is_present {
            dirty.push(slot);
        }
        SlotReplacement::FirstWrite
    }
}

/// Replace one request-wide constant without stranding the previous table.
pub(in crate::run) fn replace_constant<S>(
    store: &mut S,
    constants: &mut BTreeMap<PlanNodeId, NodeTable<TableHandle<S::Table>>>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) -> SlotReplacement
where
    S: Tables,
{
    let previous = if matches!(value, NodeTable::Absent) {
        constants.remove(&node)
    } else {
        constants.insert(node, value)
    };
    match previous {
        Some(NodeTable::Materialized(TableHandle::Owned(old))) => {
            store.release(old);
            SlotReplacement::Overwritten
        }
        Some(NodeTable::Materialized(TableHandle::Lent(_)) | NodeTable::Empty) => {
            SlotReplacement::Overwritten
        }
        None | Some(NodeTable::Absent) => SlotReplacement::FirstWrite,
    }
}
