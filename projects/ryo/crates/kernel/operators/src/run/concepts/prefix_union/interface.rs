//! Operations that combine matching syntax alternatives.

use super::types::{ResolvedUnion, UnionMaterialize};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::prefix::types::PrefixMatcherId;
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::run::concepts::prefix::types::PrefixScratch;
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::resources::interface::Resources;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run::types::PrefixPassInput;
use crate::run::types::TableHandle;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use ryo_tree::tree_read::types::Presence;
/// Materialize bound union branches from syntax matches.
pub(crate) trait PrefixUnion {
    /// Resolve all pending branch matchers of a union node, returning `None` if any branch falls back.
    fn resolve_union_branches<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl Resources,
    ) -> Option<ResolvedUnion>
    where
        S: Tables;
    /// Finalize a raw union table, releasing on error/empty and deduplicating only when needed.
    fn finish_union_table<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        shape: &ryo_table::table::schema::Shape,
        buffers: &mut FileBuffers<S>,
        raw_table: S::Table,
        rows_emitted: Result<Count, OperatorFault>,
        skip_dedup: Presence,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Resolve and materialize a `MatcherPlan::Union` node across all branches with full fault parity.
    fn materialize_union<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables;
}

/// Check whether a pending union can still yield a hit.
pub(crate) trait PendingUnion {
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside `StopsService::known`,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Option<Count>,
        scratch: &mut PrefixScratch,
    );
}
