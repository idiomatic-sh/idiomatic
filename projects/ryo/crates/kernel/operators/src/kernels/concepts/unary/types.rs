//! Borrowed input context and reusable scratch for unary kernels.
use crate::kernels::schema::GraphScratch;
use crate::operands::types::FileDomain;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::RunPhase;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowNumber;

/// Reusable worker scratch fields borrowed disjointly from `WorkerStorage::store` for unary ops.
pub(crate) struct UnaryScratch<'a> {
    /// Adjacency and reachability scratch for `Closure` / `Follow` / `Cycles`.
    pub graph: &'a mut GraphScratch,
    /// Distinct-row table for `Project`.
    pub projected: &'a mut DistinctRows,
    /// Scratch row ordinals for `Project`.
    pub numbers: &'a mut Vec<RowNumber>,
}
/// Immutable evaluation context for unary operators disjoint from `WorkerStorage`.
pub(crate) struct UnaryContext<'a> {
    /// Bound schema of this invocation's primary source.
    pub shape: &'a Shape,
    /// Active execution phase (`File` vs `AfterLastFile`).
    pub phase: RunPhase<'a>,
    /// Effective file-domain guarantee for grouping operators.
    pub file_domain: FileDomain,
}
