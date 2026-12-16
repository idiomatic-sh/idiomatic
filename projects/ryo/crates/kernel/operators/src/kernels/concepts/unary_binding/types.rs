//! Borrowed input context and reusable scratch for unary kernels.
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::kernels::schema::GraphScratch;
use crate::operands::types::FileDomain;
use crate::operator_catalog::types::OperatorCall;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::{RunPhase, WorkerStorage};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowNumber;

/// Reusable worker scratch fields borrowed disjointly from `WorkerStorage::store` for unary ops.
#[derive(Debug)]
pub struct UnaryScratch<'a> {
    /// Adjacency and reachability scratch for `Closure` / `Follow` / `Cycles`.
    pub(crate) graph: &'a mut GraphScratch,
    /// Distinct-row table for `Project`.
    pub(crate) projected: &'a mut DistinctRows,
    /// Scratch row ordinals for `Project`.
    pub(crate) numbers: &'a mut Vec<RowNumber>,
}
impl<'a, T, P> From<&'a mut WorkerStorage<T, P>> for UnaryScratch<'a> {
    fn from(state: &'a mut WorkerStorage<T, P>) -> Self {
        Self {
            graph: &mut state.graph,
            projected: &mut state.projected,
            numbers: &mut state.numbers,
        }
    }
}
/// Immutable evaluation context for unary operators disjoint from `WorkerStorage`.
#[derive(Debug)]
pub struct UnaryContext<'a> {
    /// Bound schema of this invocation's primary source.
    pub shape: &'a Shape,
    /// Active execution phase (`File` vs `AfterLastFile`).
    pub phase: RunPhase<'a>,
    /// Effective file-domain guarantee for grouping operators.
    pub file_domain: FileDomain,
}

/// A borrowed operation and its already validated compilation.
#[derive(Debug)]
pub struct UnaryStep<'a> {
    /// The requested operation and its operands.
    pub(crate) operation: &'a OperatorCall,
    /// Internal compilation details are only interpreted by the native worker.
    pub(crate) recipe: &'a StepRecipe,
}

impl AsRef<OperatorCall> for UnaryStep<'_> {
    fn as_ref(&self) -> &OperatorCall {
        self.operation
    }
}
