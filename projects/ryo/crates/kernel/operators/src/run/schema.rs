//! Data contracts and trait implementations for worker table handles and buffers.
use super::types::FrameIdentity;
use super::types::NodeTable;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixSuspendDepth;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::types::{FileBuffers, NodeRows, TableHandle, WorkerStorage};
use crate::run::types::{
    FrameColoring, FrameProtection, FrameSlot, FrameSlotEntry, KnownStop, RunPhase, StopEpoch,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
#[cfg(debug_assertions)]
use rustc_hash::FxHashSet;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::Arc;

/// The suspended frame belongs to this loan, including on an early return or unwind.
pub(crate) struct SuspendedFrame<'a, S: Tables, W: FrameAccessServicePort<Store = S>> {
    /// Never restore tables against another worker's store after a swap.
    pub(super) identity: Arc<FrameIdentity>,
    /// A displaced worker can return with a newer restriction still active.
    pub(super) depth: PrefixSuspendDepth,
    /// The worker executing the restricted request.
    pub(super) worker: &'a mut W,
    /// Caller-owned bindings restored on exit.
    pub(super) coloring: FrameColoring,
    /// The caller's protected nodes, saved on the first change.
    pub(super) protection: FrameProtection,
    /// Suspended file-local results.
    pub(super) original: Vec<FrameSlotEntry<S::Table>>,
    /// Suspended list of live slots.
    pub(super) original_dirty: Vec<FrameSlot>,
    /// Debug history of released slots.
    #[cfg(debug_assertions)]
    pub(super) original_released: FxHashSet<PlanNodeId>,
    /// Cached decisions belonging to the caller.
    pub(super) known: Vec<KnownStop>,
    /// Epoch of the caller's cached decisions.
    pub(super) known_epoch: StopEpoch,
    /// Initial epoch used to detect changes to shared request seeds.
    pub(super) entry_epoch: StopEpoch,
}
impl<S: Tables, W: FrameAccessServicePort<Store = S>> Debug for SuspendedFrame<'_, S, W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("SuspendedFrame")
            .field("slots", &self.original.len())
            .finish_non_exhaustive()
    }
}
impl<T> AsRef<T> for TableHandle<T> {
    fn as_ref(&self) -> &T {
        match self {
            Self::Owned(table) | Self::Lent(table) => table,
        }
    }
}

impl<S: Tables> AsRef<S> for FileBuffers<S> {
    fn as_ref(&self) -> &S {
        &self.store
    }
}

impl<T, P> Debug for WorkerStorage<T, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WorkerStorage))
            .field(stringify!(counts), &self.counts)
            .field(stringify!(file_slots), &self.frame.len())
            .field(stringify!(request_slots), &self.constants.len())
            .finish_non_exhaustive()
    }
}

impl<S: Tables> Debug for FileBuffers<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileBuffers))
            .field(stringify!(counts), &self.scratch.counts)
            .field(stringify!(file_slots), &self.scratch.frame.len())
            .field(stringify!(request_slots), &self.scratch.constants.len())
            .finish_non_exhaustive()
    }
}

impl<S: Tables> Debug for NodeRows<'_, S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Absent => f.write_str(stringify!(Absent)),
            Self::Empty => f.write_str(stringify!(Empty)),
            Self::Materialized(reader) => f
                .debug_struct(stringify!(Materialized))
                .field(stringify!(rows), &reader.rows())
                .field(stringify!(width), &reader.width())
                .finish_non_exhaustive(),
        }
    }
}

/// Whether replacing a memo slot overwrote an existing populated entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotReplacement {
    /// Slot was previously `Absent` for this node (first population in this file/request).
    FirstWrite,
    /// Slot already held a `Materialized` or `Empty` value for the same node (e.g. worklist re-seed).
    Overwritten,
}

/// A checked lookup keeps the plan borrow and never panics on an untrusted ordinal.
impl<'a> TryFrom<(&'a PreparedProgram, NodeAddress)> for &'a BoundNode {
    type Error = OperatorFault;

    fn try_from(
        (program, address): (&'a PreparedProgram, NodeAddress),
    ) -> Result<Self, Self::Error> {
        program
            .as_ref()
            .nodes
            .get(address.0)
            .ok_or(OperatorFault::MissingInput)
    }
}

/// A step keeps its declared scope until execution reaches the cross-file phase.
pub(crate) struct NodePhase<'a>(pub(crate) &'a BoundNode, pub(crate) &'a RunPhase<'a>);

impl From<NodePhase<'_>> for StepScope {
    fn from(NodePhase(node, phase): NodePhase<'_>) -> Self {
        match phase {
            RunPhase::File(_) => node.lifetime,
            RunPhase::AfterLastFile(_) => Self::CrossFile,
        }
    }
}

impl<'a, S: Tables> From<(&'a FileBuffers<S>, PlanNodeId)> for NodeRows<'a, S> {
    fn from((frame, node): (&'a FileBuffers<S>, PlanNodeId)) -> Self {
        match <&NodeTable<_>>::from((&frame.scratch, node)) {
            NodeTable::Absent => Self::Absent,
            NodeTable::Empty => Self::Empty,
            NodeTable::Materialized(value) => Self::Materialized(frame.store.read(value.as_ref())),
        }
    }
}

impl<S: Tables> From<(&FileBuffers<S>, PlanNodeId)> for NodeTable<S::Table> {
    fn from((frame, node): (&FileBuffers<S>, PlanNodeId)) -> Self {
        match <&NodeTable<_>>::from((&frame.scratch, node)) {
            NodeTable::Absent => Self::Absent,
            NodeTable::Empty => Self::Empty,
            NodeTable::Materialized(value) => Self::Materialized(value.as_ref().clone()),
        }
    }
}
