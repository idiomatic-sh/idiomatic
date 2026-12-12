//! Borrowed input context and reusable scratch for unary kernels.
use crate::run::types::RunPhase;
/// Reusable worker scratch fields borrowed disjointly from `WorkerStorage::store` for unary ops.
pub(crate) struct UnaryScratch<'a> {
    /// Adjacency and reachability scratch for `Closure` / `Follow` / `Cycles`.
    pub graph: &'a mut crate::kernels::schema::GraphScratch,
    /// Distinct-row table for `Project`.
    pub projected: &'a mut crate::run::concepts::row_groups::schema::DistinctRows,
    /// Scratch row ordinals for `Project`.
    pub numbers: &'a mut Vec<ryo_table::RowNumber>,
}
/// Immutable evaluation context for unary operators disjoint from `WorkerStorage`.
pub(crate) struct UnaryContext<'a, R> {
    /// Bound schema of this invocation's primary source.
    pub shape: &'a ryo_table::Shape,
    /// Active execution phase (`File` vs `AfterLastFile`).
    pub phase: RunPhase<'a>,
    /// Effective file-domain guarantee for grouping operators.
    pub file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
    /// Worker resources (source bytes and symbol dictionary).
    pub resources: &'a mut R,
}
