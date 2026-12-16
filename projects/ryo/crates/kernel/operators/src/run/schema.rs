//! Data contracts and trait implementations for worker table handles and buffers.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::types::RunPhase;
use crate::run::types::{FileBuffers, NodeRows, TableHandle, WorkerStorage};
use crate::steps::types::NodeAddress;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};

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
pub(super) enum SlotReplacement {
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
