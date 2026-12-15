//! One physical source, before the driver requests its rows.
use crate::prepare::types::PreparedProgram;
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_table::table::schema::Shape;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// A provider relation and the declared shape of its lent tables.
#[derive(Clone, Copy, Debug)]
pub struct FactSource<'a> {
    /// Prepared graph holding declared provider demands.
    pub program: &'a PreparedProgram,
    /// Physical source bound to this logical input.
    pub relation: RelationInput,
    /// Required width, resolved at preparation.
    pub shape: &'a Shape,
}

/// Outcome of resolving one input ordinal before pulling any upstream node or relation fill.
pub enum ResolvedInput<'p, 't, S: Tables + 't> {
    /// The input reader is already opened and counted.
    Ready(S::Reader<'t>),
    /// The input requires filling or reading a relation fact.
    Fact(FactSource<'p>),
    /// The input requires evaluating an upstream node first.
    Node(PlanNodeId),
}

impl<'t, S: Tables + 't> std::fmt::Debug for ResolvedInput<'_, 't, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ready(_) => f.write_str("Ready"),
            Self::Fact(fact) => f.debug_tuple("Fact").field(fact).finish(),
            Self::Node(id) => f.debug_tuple("Node").field(id).finish(),
        }
    }
}
