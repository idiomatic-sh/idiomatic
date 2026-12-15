//! Operations that publish materialized syntax matches.

use super::types::WriteSpec;
use crate::compare::types::LiteralWord;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix::types::MatcherFileState;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::FileBuffers;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::run::types::TableHandle;
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::Position;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Materialize and deduplicate tables directly from syntax matches.
pub(crate) trait PrefixTables {
    /// Evaluate a deferred `Pending*` tree-pattern matcher on first demand and return its updated state.
    fn resolve_pending_state<S>(
        &self,
        matcher: super::types::PendingMatcher<'_>,
        extent: NativeExtent,
        state: MatcherFileState,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Option<MatcherFileState>
    where
        S: Tables;
    /// Deduplicate `raw_table` into `spec.node`'s output writer and release `raw_table`.
    fn deduplicate_table<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        spec: &WriteSpec<'_>,
        raw_table: S::Table,
        room: RowCount,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Write packed hit tuples (`stride` positions per row) into a new `S::Table`, optionally deduplicating.
    fn write_hit_tuples<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
        spec: &WriteSpec<'_>,
        positions: &[Position],
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Materialize a pure kind-only single-node matcher directly from `FileTree::ids_of_kind`.
    fn materialize_all_kinds<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
        required_kinds: &[LiteralWord],
        extent: NativeExtent,
        spec: &WriteSpec<'_>,
    ) -> Result<NodeTable<TableHandle<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Materialize a resolved prefix matcher state into a [`NodeTable`] (or `Ok(None)` on fallback).
    fn materialize_resolved_state<S>(
        &self,
        matcher: &crate::prepare::concepts::prefix::types::PrefixMatcher,
        state: MatcherFileState,
        spec: &WriteSpec<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables;
    /// Lazily materialize a single-node or tree-pattern `node` from `PrefixScratch` if evaluated.
    fn materialize_prefix<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<TableHandle<S::Table>>>, OperatorFault>
    where
        S: Tables;
}
