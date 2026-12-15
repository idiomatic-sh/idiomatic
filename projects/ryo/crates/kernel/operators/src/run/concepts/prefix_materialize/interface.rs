//! Operations that publish materialized syntax matches.
use super::types::{MatchSource, PendingMatcher, ProjectedWord, WriteSpec};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::MatcherFileState;
use crate::prepare::concepts::prefix::types::{ChildCountSpec, PrefixMatcher, PrefixOutCol};
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::types::WorkerStorage;
use crate::run::types::{FileBuffers, NativeExtent, NodeTable, PrefixPassInput, SourceSpelling};
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::{CellWord, Position, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Materialize and deduplicate tables directly from syntax matches.
pub trait PrefixMaterializeServicePort {
    /// Evaluate a deferred `Pending*` tree-pattern matcher on first demand and return its updated state.
    fn resolve_pending_state<T, Prepared>(
        &self,
        matcher: PendingMatcher<'_>,
        extent: NativeExtent,
        state: MatcherFileState,
        buffers: &mut WorkerStorage<T, Prepared>,
        inputs: &HitColumns<'_>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Option<MatcherFileState>;
    /// Deduplicate `raw_table` into `spec.node`'s output writer and release `raw_table`.
    ///
    /// # Errors
    /// Returns the shape, writer or projection fault that prevented deduplication.
    fn deduplicate_table<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        spec: &WriteSpec<'_>,
        raw_table: S::Table,
        room: RowCount,
    ) -> Result<NodeTable<S::Table>, OperatorFault>
    where
        S: Tables;
    /// Write packed hit tuples (`stride` positions per row) into a new `S::Table`, optionally deduplicating.
    ///
    /// # Errors
    /// Returns the first projection, span, writer or deduplication fault.
    fn write_hit_tuples<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl FileResourcesServicePort,
        spec: &WriteSpec<'_>,
        positions: &[Position],
    ) -> Result<NodeTable<S::Table>, OperatorFault>
    where
        S: Tables;
    /// Materialize a pure kind-only single-node matcher directly from `FileTree::ids_of_kind`.
    ///
    /// # Errors
    /// Propagates faults from projecting the selected positions into rows.
    fn materialize_all_kinds<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl FileResourcesServicePort,
        required_kinds: &[LiteralWord],
        extent: NativeExtent,
        spec: &WriteSpec<'_>,
    ) -> Result<NodeTable<S::Table>, OperatorFault>
    where
        S: Tables;
    /// Materialize a resolved prefix matcher state into a [`NodeTable`] (or `Ok(None)` on fallback).
    ///
    /// # Errors
    /// Propagates faults from reading and writing the resolved hits.
    fn materialize_resolved_state<S>(
        &self,
        matcher: &PrefixMatcher,
        state: MatcherFileState,
        spec: &WriteSpec<'_>,
        buffers: &mut FileBuffers<S>,
        inputs: &HitColumns<'_>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<Option<NodeTable<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Lazily materialize a single-node or tree-pattern `node` from `PrefixScratch` if evaluated.
    ///
    /// # Errors
    /// Returns any fault raised while projecting the active matcher into a table.
    fn materialize_prefix<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        source: MatchSource<'_>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<Option<NodeTable<S::Table>>, OperatorFault>
    where
        S: Tables;
    /// Evaluate the visible child count for one matched register.
    ///
    /// # Errors
    /// Returns an invalid span fault if a child guard cannot inspect its text.
    fn child_count_word(
        &self,
        spec: &WriteSpec<'_>,
        at: Position,
        count_spec: &ChildCountSpec,
        input: &PrefixPassInput<'_>,
    ) -> Result<CellWord, OperatorFault>;

    /// Check base text even if the output omits the token.
    ///
    /// # Errors
    /// Returns an invalid span fault when the base token requires unavailable text.
    fn validate_hit(
        &self,
        spec: &WriteSpec<'_>,
        tuple: &[Position],
        columns: &HitColumns<'_>,
        source: OpenFileBytes<'_>,
    ) -> Result<(), OperatorFault>;
    /// Decode a matched value without mutating the file dictionary.
    ///
    /// # Errors
    /// Returns a fault for a missing register, unbound column or invalid text span.
    fn project_hit<'a>(
        &self,
        spec: &WriteSpec<'a>,
        col: PrefixOutCol,
        tuple: &[Position],
        columns: &HitColumns<'a>,
        source: OpenFileBytes<'_>,
        spelling: &'a mut SourceSpelling,
    ) -> Result<ProjectedWord<'a>, OperatorFault>;
}
