//! Worker recipe caching and installation of completed results.
use super::interface::NodePublicationServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::prepare::types::StepScope;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::schema::SlotReplacement;
use crate::run::types::FrameSlotEntry;
use crate::run::types::Materialization::{Counted, Unseen};
use crate::run::types::Publication;
use crate::run::types::StopEpoch;
use crate::run::types::WorkerStorage;
use crate::run::types::{FileBuffers, FrameColoring, NodeTable, TableHandle};
use crate::run::types::{FrameSlot, OperatorsPoint, SlotDirty};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Own the recorder that observes frame and constant replacement.
#[derive(Clone)]
pub(super) struct NodePublicationService<I, State> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
    /// The selected recipes at rest, or the borrowed frame during publication.
    state: State,
}
impl<I: Instruments, W: WorkerRecipeServicePort> NodePublicationService<I, W> {
    /// Keep the same observer for constant and file-frame writes.
    pub(super) fn new(instruments: I, recipes: W) -> Self {
        Self {
            instruments,
            state: recipes,
        }
    }
}
impl<I: Instruments, W: WorkerRecipeServicePort> NodePublicationServicePort
    for NodePublicationService<I, W>
{
    type Recipes = W;
    fn recipes(&self) -> &W {
        &self.state
    }
    type Session<'a, S>
        = NodePublicationService<&'a I, &'a mut FileBuffers<S>>
    where
        Self: 'a,
        S: Tables + 'a;
}

impl<I: Instruments, W: WorkerRecipeServicePort> ObservationServicePort
    for NodePublicationService<I, W>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<'a, I, W, S> From<(&'a W, &'a mut FileBuffers<S>)>
    for NodePublicationService<&'a I, &'a mut FileBuffers<S>>
where
    W: NodePublicationServicePort + ObservationServicePort<Kit = I>,
    S: Tables,
{
    fn from((worker, frame): (&'a W, &'a mut FileBuffers<S>)) -> Self {
        Self {
            instruments: worker.operation_observer(),
            state: frame,
        }
    }
}
impl<I: Instruments, S: Tables> PublicationSessionServicePort<S>
    for NodePublicationService<&I, &mut FileBuffers<S>>
{
    fn install(&mut self, node: PlanNodeId, publication: Publication<S::Table>, scope: StepScope) {
        let buffers = &mut *self.state;
        let value = publication.0;
        let kit = self.instruments;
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
