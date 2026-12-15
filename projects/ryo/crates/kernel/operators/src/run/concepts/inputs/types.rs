//! One physical source, before the driver requests its rows.
use crate::prepare::types::PreparedProgram;
use crate::steps::types::{PlanNodeId, RelationInput};
use ryo_table::table::schema::Shape;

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
#[derive(Debug)]
pub enum ResolvedInput<'p, Reader> {
    /// The input reader is already opened and counted.
    Ready(Reader),
    /// The input requires filling or reading a relation fact.
    Fact(FactSource<'p>),
    /// The input requires evaluating an upstream node first.
    Node(PlanNodeId),
}
