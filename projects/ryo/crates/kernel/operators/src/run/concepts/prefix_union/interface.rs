//! Operations that combine matching syntax alternatives.
use super::types::UnionMaterialize;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixScratch;
use crate::prepare::concepts::prefix::types::{
    PrefixMatcher, PrefixMatcherId, SyntaxPrefixProgram,
};
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::prefix_materialize::types::PrefixResolution;
use crate::run::types::{NativeExtent, NodeTable, PrefixPassInput, WorkerStorage};
use crate::steps::types::RelationInput;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Materialize bound union branches from syntax matches.
pub trait PrefixUnionServicePort {
    /// Require a common native extent across every element and edge relation.
    fn resolve_matcher_extent(
        &self,
        prefix: &SyntaxPrefixProgram,
        matcher: &PrefixMatcher,
        resolve: impl FnMut(RelationInput) -> NativeExtent,
    ) -> PrefixResolution<NativeExtent>;
    /// Propagate settled branch outcomes to their active unions.
    fn prescreen_union_matchers(&self, program: &SyntaxPrefixProgram, scratch: &mut PrefixScratch);

    /// Borrow the selected store and the current dictionary for one file operation.
    fn writer<'a, S, R>(
        &'a self,
        store: &'a mut S,
        resources: &'a mut R,
    ) -> impl PrefixUnionWriterServicePort<S> + 'a
    where
        S: Tables,
        R: FileResourcesServicePort;
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside the stop policy,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    ///
    /// # Errors
    /// Propagates a malformed anchor from a pending branch.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Count,
        scratch: &mut PrefixScratch,
    ) -> Result<(), OperatorFault>;
}

/// Materialize all branches against the same store and dictionary.
pub trait PrefixUnionWriterServicePort<S: Tables> {
    /// Resolve and materialize a `MatcherPlan::Union` node across all branches with full fault parity.
    ///
    /// # Errors
    /// Returns any fault raised while projecting or combining the branch rows.
    fn materialize_union(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault>;
}
