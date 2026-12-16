//! Publish request seeds and dictionary bindings on the caller-selected frame.

use super::interface::FrameOwnerServicePort;
use super::types::{FrameLoan, FrameView};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::concepts::request_seed::interface::RequestSeedServicePort;
use crate::run::constants::ROWS_IN;
use crate::run::schema::SlotReplacement;
use crate::run::types::{FileBuffers, OperatorsPoint};
use crate::run::types::{FrameSlot, FrameSlotEntry, KnownStop, SlotDirty, StopEpoch};
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::WordMap;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::borrow::Borrow;

/// Worker-local store and retained data with the selected publication recorder.
pub(super) struct FrameOwnerService<S: Tables, I> {
    /// The frame selected at construction.
    frame: FileBuffers<S>,
    /// Recorder for successful publications.
    instruments: I,
}
impl<S: Tables, I: Instruments> FrameOwnerService<S, I> {
    /// Retain the selected store for this worker's lifetime.
    pub(super) fn new(store: S, instruments: I) -> Self {
        Self {
            frame: FileBuffers::from(store),
            instruments,
        }
    }
}
impl<S: Tables, I: Instruments> ObservationServicePort for FrameOwnerService<S, I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<S: Tables, I: Instruments> FrameOwnerServicePort for FrameOwnerService<S, I> {
    type Store = S;
    fn view(&self) -> FrameView<'_, S> {
        FrameView::from(&self.frame)
    }
    fn lend(&mut self) -> FrameLoan<'_, S> {
        FrameLoan(&mut self.frame)
    }
}
impl<S: Tables, I> Borrow<FileBuffers<S>> for FrameOwnerService<S, I> {
    fn borrow(&self) -> &FileBuffers<S> {
        &self.frame
    }
}
impl<S: Tables, I: Instruments> RequestSeedServicePort for &mut FrameOwnerService<S, I> {
    type Store = S;
    fn publish(self, node: PlanNodeId, value: S::Table) {
        let worker = self;
        let rows = worker.frame.store.read(&value).rows();
        let input = MeasurementCount {
            name: ROWS_IN.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        worker.instruments.measure_with_counts(
            OperatorsPoint::WorkerFrame.into(),
            &[input],
            || {
                let state = &mut worker.frame.scratch;
                expire(&mut state.known_epoch, &mut state.known);
                let previous = state
                    .constants
                    .insert(node, NodeTable::Materialized(TableHandle::Owned(value)));
                if let Some(NodeTable::Materialized(TableHandle::Owned(old))) = previous {
                    worker.frame.store.release(old);
                }
            },
        );
    }
    fn publish_words(self, slot: &S::Validated, map: WordMap) {
        let rows = self.frame.store.raw(slot).rows();
        let input = MeasurementCount {
            name: ROWS_IN.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        self.instruments
            .measure_with_counts(OperatorsPoint::WorkerWords.into(), &[input], || {
                self.frame.store.bind_words(slot, map);
            });
    }
}

impl<W: FrameAccessServicePort> FrameStorageServicePort for &mut W {
    type Table = <W::Store as PackTablesServicePort>::Table;
    fn clear_known(self) {
        let state = &mut self.frame_state().scratch;
        expire(&mut state.known_epoch, &mut state.known);
    }
    fn release_frame_slot(self, node: PlanNodeId) {
        let FileBuffers {
            store,
            scratch: state,
        } = self.frame_state();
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
                store.release(table);
            }
        }
    }
    fn clear_dirty(self) {
        let FileBuffers {
            store,
            scratch: state,
        } = self.frame_state();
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
                    store.release(value);
                }
            }
        }
    }
    fn clear_constants(self) {
        let FileBuffers {
            store,
            scratch: state,
        } = self.frame_state();
        for (_, node) in std::mem::take(&mut state.constants) {
            if let NodeTable::Materialized(TableHandle::Owned(value)) = node {
                store.release(value);
            }
        }
    }
    fn replace_frame(
        self,
        slot: FrameSlot,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement {
        let FileBuffers {
            store,
            scratch: state,
        } = self.frame_state();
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
        self,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement {
        let FileBuffers {
            store,
            scratch: state,
        } = self.frame_state();
        let previous = if matches!(value, NodeTable::Absent) {
            state.constants.remove(&node)
        } else {
            state.constants.insert(node, value)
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
}

/// A wrapped epoch must never revive a stale answer.
fn expire(epoch: &mut StopEpoch, known: &mut [KnownStop]) {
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
