//! Operations that combine matching syntax alternatives.
use super::types::{ResolvedUnion, UnionMaterialize};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixScratch;
use crate::prepare::concepts::prefix::types::{
    PrefixMatcher, PrefixMatcherId, SyntaxPrefixProgram,
};
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::prefix_materialize::types::PrefixResolution;
use crate::run::types::{FileBuffers, NativeExtent, NodeTable, PrefixPassInput};
use crate::steps::types::RelationInput;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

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

    /// Resolve all pending branch matchers of a union node, returning `None` if any branch falls back.
    fn resolve_union_branches<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Option<ResolvedUnion>
    where
        S: Tables;
    /// Finalize a raw union table, releasing on error/empty and deduplicating only when needed.
    ///
    /// # Errors
    /// Propagates a row emission fault or a failure to deduplicate the union.
    fn finish_union_table<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        shape: &Shape,
        buffers: &mut FileBuffers<S>,
        raw_table: S::Table,
        rows_emitted: Result<Count, OperatorFault>,
        skip_dedup: Presence,
    ) -> Result<NodeTable<S::Table>, OperatorFault>
    where
        S: Tables;
    /// Resolve and materialize a `MatcherPlan::Union` node across all branches with full fault parity.
    ///
    /// # Errors
    /// Returns any fault raised while projecting or combining the branch rows.
    fn materialize_union<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<Option<NodeTable<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside the stop policy,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Count,
        scratch: &mut PrefixScratch,
    );
}
