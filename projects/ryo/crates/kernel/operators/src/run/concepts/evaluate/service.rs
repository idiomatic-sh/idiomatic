//! Worker recipe caching and installation of completed results.
use super::interface::EvaluateServicePort;
use crate::compare::types::{
    AnswerBank, AnswerPages, AnswerScope, AnswerSlot, BoundPredicate, Scalar,
};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::recipe::types::RecipeScope;
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::schema::SlotReplacement;
use crate::run::types::FrameSlotEntry;
use crate::run::types::Materialization::{Counted, Unseen};
use crate::run::types::Publication;
use crate::run::types::StopEpoch;
use crate::run::types::WorkerStorage;
use crate::run::types::{FileBuffers, FrameColoring, NodeTable, RunPhase, TableHandle, WriterSlot};
use crate::run::types::{FrameSlot, OperatorsPoint, SlotDirty};
use crate::steps::types::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Own the recorder that observes frame and constant replacement.
#[derive(Clone)]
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
        publication: Publication<S::Table>,
        scope: StepScope,
    ) where
        S: Tables,
    {
        let value = publication.0;
        let kit = &self.instruments;
        let point = OperatorsPoint::Install.into();
        let start = kit.enter(point);

        let state = &mut buffers.scratch;
        let overwritten = match scope {
            StepScope::CrossFile => buffers.store.replace_constant(state, node, value),
            StepScope::PerFile => {
                #[cfg(debug_assertions)]
                if matches!(state.coloring, FrameColoring::Colored(_)) {
                    debug_assert!(
                        !state.released_nodes.contains(&node),
                        "writing PlanNodeId({node:?}) after static release in same file"
                    );
                }
                let slot = FrameSlot::from((&state.coloring, &state.protected, node));
                buffers.store.replace_frame(state, slot, node, value)
            }
        };
        if overwritten == SlotReplacement::Overwritten {
            buffers.store.clear_known(state);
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

impl<S: Tables> WorkerRecipeServicePort for S {
    fn cached_recipe(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        id: PlanNodeId,
        node: &BoundNode,
    ) -> Option<Arc<PreparedStep>> {
        let ordinal = NodeAddress::from(id).0;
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
            let _slot = self.ensure_output_slot(state, WriterSlot::Output(id), &node.shape);
        }
        found
    }
    fn store_recipe(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        id: PlanNodeId,
        node: &BoundNode,
        mut step: PreparedStep,
    ) -> Result<Arc<PreparedStep>, OperatorFault> {
        let ordinal = NodeAddress::from(id).0;
        if let BoundOperation::Select(selection) = &mut step.0.data {
            retain(&mut selection.condition, &mut state.answers);
            for value in &mut selection.values {
                retain(value, &mut state.answers);
            }
        }
        if state.steps.len() <= ordinal {
            state.steps.resize_with(ordinal + 1, || None);
        }
        let Some(slot) = state.steps.get_mut(ordinal) else {
            return Err(OperatorFault::NotRun);
        };
        let bound = Arc::new(step);
        *slot = Some(Arc::clone(&bound));
        let _slot = self.ensure_output_slot(state, WriterSlot::Output(id), &node.shape);
        Ok(bound)
    }
    fn output_rows(&self, output: &NodeTable<TableHandle<Self::Table>>) -> RowCount {
        match output {
            NodeTable::Materialized(value) => self.read(value.as_ref()).rows(),
            NodeTable::Absent | NodeTable::Empty => 0.into(),
        }
    }
    fn release_temporaries(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        mark: Count,
    ) {
        for owned in state.temporaries.drain(usize::from(mark)..) {
            self.release(owned);
        }
    }
}

impl<S: Tables> FrameAccountingServicePort for S {
    fn count_run(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
    ) {
        let ordinal = NodeAddress::from(node).0;
        let first_run = if let Some(made) = state.made.get_mut(ordinal) {
            std::mem::replace(made, Counted) == Unseen
        } else {
            state.made.resize(ordinal, Unseen);
            state.made.push(Counted);
            true
        };
        if first_run {
            state.counts.nodes_made = (u64::from(state.counts.nodes_made) + 1).into();
        }
        state.counts.step_runs = (u64::from(state.counts.step_runs) + 1).into();
    }

    fn clear_temporary_subgraph(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        nodes: &[PlanNodeId],
    ) {
        for &node in nodes {
            self.release_frame_slot(state, node);
            if let Some(known) = state.known.get_mut(NodeAddress::from(node).0) {
                known.epoch = StopEpoch(0);
            }
        }
    }
}
impl<S: Tables> FrameStorageServicePort for S {
    fn clear_known(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>) {
        let epoch = &mut state.known_epoch;
        let known = &mut state.known;
        let next = epoch.0.wrapping_add(1);
        if next == 0 {
            for entry in known {
                entry.epoch = StopEpoch(0);
            }
            *epoch = StopEpoch(1);
        } else {
            *epoch = StopEpoch(next);
        }
    }

    fn release_frame_slot(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
    ) {
        let slot_idx =
            usize::try_from(FrameSlot::from((&state.coloring, &state.protected, node)).0)
                .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == node
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let NodeTable::Materialized(TableHandle::Owned(table)) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
            {
                self.release(table);
            }
        }
    }
    fn clear_dirty(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>) {
        for slot_id in state.frame_dirty.drain(..) {
            let Ok(slot_idx) = usize::try_from(slot_id.0) else {
                continue;
            };
            if let Some(entry) = state.frame.get_mut(slot_idx) {
                entry.owner = PlanNodeId::from(u32::MAX);
                entry.dirty = SlotDirty::Clean;
                if let NodeTable::Materialized(TableHandle::Owned(value)) =
                    std::mem::replace(&mut entry.value, NodeTable::Absent)
                {
                    self.release(value);
                }
            }
        }
    }
    fn clear_constants(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>) {
        for (_, node) in std::mem::take(&mut state.constants) {
            if let NodeTable::Materialized(TableHandle::Owned(value)) = node {
                self.release(value);
            }
        }
    }
    fn replace_frame(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        slot: FrameSlot,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement {
        let frame = &mut state.frame;
        let dirty = &mut state.frame_dirty;
        let is_present = !matches!(value, NodeTable::Absent);
        let slot_idx = usize::try_from(slot.0).unwrap_or(usize::MAX);
        if let Some(entry) = frame.get_mut(slot_idx) {
            let was_absent = matches!(entry.value, NodeTable::Absent);
            let same_owner_present = !was_absent && entry.owner == node;
            if let NodeTable::Materialized(TableHandle::Owned(old)) =
                std::mem::replace(&mut entry.value, value)
            {
                self.release(old);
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
            frame.resize_with(slot_idx, FrameSlotEntry::default);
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
    fn replace_constant(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement {
        let constants = &mut state.constants;
        let previous = if matches!(value, NodeTable::Absent) {
            constants.remove(&node)
        } else {
            constants.insert(node, value)
        };
        match previous {
            Some(NodeTable::Materialized(TableHandle::Owned(old))) => {
                self.release(old);
                SlotReplacement::Overwritten
            }
            Some(NodeTable::Materialized(TableHandle::Lent(_)) | NodeTable::Empty) => {
                SlotReplacement::Overwritten
            }
            None | Some(NodeTable::Absent) => SlotReplacement::FirstWrite,
        }
    }
}

/// Allocate lock-free answer page slots for the regex/glob predicates in one worker’s private expression.
fn retain(expr: &mut Scalar, bank: &mut AnswerBank) {
    match expr {
        Scalar::Test(test, subject, scope) => {
            if matches!(
                test.as_ref(),
                BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
            ) {
                let slot = AnswerSlot(bank.matchers.len());
                bank.matchers.push(AnswerPages::default());
                *scope = AnswerScope::Worker(slot);
            }
            retain(subject, bank);
        }
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            retain(left, bank);
            retain(right, bank);
        }
        Scalar::Member(left, items, _) => {
            retain(left, bank);
            for item in items {
                retain(item, bank);
            }
        }
        Scalar::MemberSet(left, ..) | Scalar::Not(left) => retain(left, bank),
        Scalar::Call(_, operands) | Scalar::RejectedPattern(_, _, operands) => {
            for item in operands {
                retain(item, bank);
            }
        }
        Scalar::Column(..) | Scalar::Value(..) => {}
    }
}
