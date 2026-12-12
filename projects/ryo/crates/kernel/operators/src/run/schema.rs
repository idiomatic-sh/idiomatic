//! Data contracts and trait implementations for worker table handles and buffers.
use crate::prepare::concepts::steps::types::{PlanNodeId, RelationInput};
use crate::run::types::{FileBuffers, NodeRows, TableHandle};
use ryo_table::{StoredRead as _, Tables};

impl<T> AsRef<T> for TableHandle<T> {
    fn as_ref(&self) -> &T {
        match self {
            Self::Owned(table) | Self::Lent(table) => table,
        }
    }
}

impl<S: Tables> std::fmt::Debug for FileBuffers<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(FileBuffers))
            .field(stringify!(counts), &self.as_ref().counts)
            .field(stringify!(file_slots), &self.as_ref().frame.len())
            .field(stringify!(request_slots), &self.as_ref().constants.len())
            .finish_non_exhaustive()
    }
}

impl<S: Tables> std::fmt::Debug for NodeRows<'_, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
    pub program: &'a crate::prepare::types::PreparedProgram,
    /// Physical source bound to this logical input.
    pub relation: RelationInput,
    /// Required width, resolved at preparation.
    pub shape: &'a ryo_table::Shape,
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

/// Whether replacing a memo slot overwrote an existing populated entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotReplacement {
    /// Slot was previously `Absent` for this node (first population in this file/request).
    FirstWrite,
    /// Slot already held a `Materialized` or `Empty` value for the same node (e.g. worklist re-seed).
    Overwritten,
}
