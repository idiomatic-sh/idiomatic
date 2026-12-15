//! Data contracts and trait implementations for worker table handles and buffers.
use crate::prepare::types::PreparedProgram;
use crate::run::types::{FileBuffers, NodeRows, TableHandle, WorkerStorage};
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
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

/// A provider relation and the declared shape of its lent tables.
#[derive(Clone, Copy)]
pub(crate) struct FactSource<'a> {
    /// Prepared graph holding declared provider demands.
    pub program: &'a PreparedProgram,
    /// Physical source bound to this logical input.
    pub relation: RelationInput,
    /// Required width, resolved at preparation.
    pub shape: &'a Shape,
}

/// Outcome of resolving one input ordinal before pulling any upstream node or relation fill.
pub(crate) enum ResolvedInput<'p, 't, S: Tables + 't> {
    /// The input reader is already opened and counted.
    Ready(S::Reader<'t>),
    /// The input requires filling or reading a relation fact.
    Fact(FactSource<'p>),
    /// The input requires evaluating an upstream node first.
    Node(PlanNodeId),
}
