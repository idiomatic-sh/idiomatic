//! Named domain data and its conversions.
use crate::fact_reader::types::FactSource;
use crate::steps::types::PlanNodeId;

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
