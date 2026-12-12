//! Operations that combine matching syntax alternatives.

use super::types::UnionMaterialize;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run::types::TableHandle;
use ryo_table::Count;
use ryo_table::Tables;
use ryo_tree::Presence;
/// Materialize bound union branches from syntax matches.
pub(crate) trait PrefixUnion {
    /// Finalize a raw union table, releasing on error/empty and deduplicating only when needed.
    fn finish_union_table<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        shape: &ryo_table::Shape,
        buffers: &mut FileBuffers<S>,
        raw_table: S::Table,
        rows_emitted: Count,
        skip_dedup: Presence,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Resolve and materialize a [`MatcherPlan::Union`] node across all branches with full fault parity.
    fn materialize_union<S>(
        &self,
        ctx: &UnionMaterialize<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables;
}
