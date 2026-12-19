//! Data contracts and trait implementations for worker table handles and buffers.
use super::types::NodeTable;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixSuspendDepth;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::types::RunPhase;
use crate::run::types::{FileBuffers, NodeRows, TableHandle, WorkerStorage};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use std::fmt::{Debug, Formatter, Result as FmtResult};

/// Restoration authority for one nesting level of the borrowed worker.
pub(crate) struct SuspendedFrame<W: FrameAccessServicePort> {
    /// An enclosing loan must not restore over a forgotten inner restriction.
    pub(super) depth: PrefixSuspendDepth,
    /// The owner borrowing the worker's store and instrumentation.
    pub(crate) worker: W,
}

impl<W: FrameAccessServicePort> Debug for SuspendedFrame<W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("SuspendedFrame")
            .field("depth", &self.depth)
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

impl<R: StoredReadServicePort> Debug for NodeRows<R> {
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

/// Crate-internal wrapper for a checked [`BoundNode`] borrow resolved from [`NodeAddress`].
pub(crate) struct ProgramNode<'a>(pub(crate) &'a BoundNode);

/// A checked lookup keeps the plan borrow and never panics on an untrusted ordinal.
impl<'a> TryFrom<(&'a PreparedProgram, NodeAddress)> for ProgramNode<'a> {
    type Error = OperatorFault;

    fn try_from(
        (program, address): (&'a PreparedProgram, NodeAddress),
    ) -> Result<Self, Self::Error> {
        program
            .as_ref()
            .nodes
            .get(address.0)
            .map(Self)
            .ok_or(OperatorFault::MissingInput)
    }
}

/// A step keeps its declared scope until execution reaches the cross-file phase.
pub(crate) struct NodePhase<'a>(pub(crate) &'a BoundNode, pub(crate) &'a RunPhase<'a>);

/// Crate-internal wrapper for a [`StepScope`] resolved from [`NodePhase`].
pub(crate) struct PhaseScope(pub(crate) StepScope);

impl From<NodePhase<'_>> for PhaseScope {
    fn from(NodePhase(node, phase): NodePhase<'_>) -> Self {
        Self(match phase {
            RunPhase::File(_) => node.lifetime,
            RunPhase::AfterLastFile(_) => StepScope::CrossFile,
        })
    }
}

impl<'a, S: Tables> From<(&'a FileBuffers<S>, PlanNodeId)> for NodeRows<S::Reader<'a>> {
    fn from((frame, node): (&'a FileBuffers<S>, PlanNodeId)) -> Self {
        match StorageTable::from((&frame.scratch, node)).0 {
            NodeTable::Absent => Self::Absent,
            NodeTable::Empty => Self::Empty,
            NodeTable::Materialized(value) => Self::Materialized(frame.store.read(value.as_ref())),
        }
    }
}

impl<S: Tables> From<(&FileBuffers<S>, PlanNodeId)> for NodeTable<S::Table> {
    fn from((frame, node): (&FileBuffers<S>, PlanNodeId)) -> Self {
        match StorageTable::from((&frame.scratch, node)).0 {
            NodeTable::Absent => Self::Absent,
            NodeTable::Empty => Self::Empty,
            NodeTable::Materialized(value) => Self::Materialized(value.as_ref().clone()),
        }
    }
}
