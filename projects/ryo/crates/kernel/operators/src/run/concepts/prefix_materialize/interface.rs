//! Operations that publish materialized syntax matches.
use super::types::{MatchSource, PendingMatcher, WriteSpec};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::MatcherFileState;
use crate::prefix::types::PrefixResolution;
use crate::prepare::concepts::prefix::types::PrefixOutCol;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::types::WorkerStorage;
use crate::run::types::{NativeExtent, NodeTable, SourceSpelling};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::table::types::{CellWord, Position, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Materialize and deduplicate tables directly from syntax matches.
pub trait PrefixMaterializeServicePort {
    /// Observer retained from the worker policy.
    type Kit: Instruments;
    /// Use the same observer for each output table.
    fn observer(&self) -> &Self::Kit;

    /// Select a writer bound to this file's dictionary and table store.
    type Writer<'a, S, R>: PrefixWriterServicePort<S>
        + ObservationServicePort<Kit = Self::Kit>
        + GroupWorkerServicePort
        + From<(&'a Self, &'a mut S, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        R: FileResourcesServicePort + 'a;
}
/// Project matches using the dictionary and store bound at the start of the operation.
pub trait PrefixWriterServicePort<S: Tables> {
    /// Evaluate a deferred `Pending*` tree-pattern matcher on first demand and return its updated state.
    ///
    /// # Errors
    /// Propagates a malformed anchor from a demanded pattern.
    fn resolve_pending_state(
        &mut self,
        matcher: PendingMatcher<'_>,
        extent: NativeExtent,
        state: MatcherFileState,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<MatcherFileState>, OperatorFault>;
    /// Deduplicate `raw_table` into `spec.node`'s output writer and release `raw_table`.
    ///
    /// # Errors
    /// Returns the shape, writer or projection fault that prevented deduplication.
    fn deduplicate_table(
        &mut self,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        spec: &WriteSpec<'_>,
        raw_table: S::Table,
        room: RowCount,
    ) -> Result<NodeTable<S::Table>, OperatorFault>;
    /// Write packed hit tuples (`stride` positions per row) into a new `S::Table`, optionally deduplicating.
    ///
    /// # Errors
    /// Returns the first projection, span, writer or deduplication fault.
    fn write_hit_tuples(
        &mut self,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        inputs: &HitColumns<'_>,
        spec: &WriteSpec<'_>,
        positions: &[Position],
    ) -> Result<NodeTable<S::Table>, OperatorFault>;
    /// Lazily materialize a single-node or tree-pattern `node` from `PrefixScratch` if evaluated.
    ///
    /// # Errors
    /// Returns any fault raised while projecting the active matcher into a table.
    fn materialize_prefix(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut WorkerStorage<S::Table, S::Prepared>,
        source: MatchSource<'_>,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault>;
    /// Check base text even if the output omits the token.
    ///
    /// # Errors
    /// Returns an invalid span fault when the base token requires unavailable text.
    fn validate_hit(
        &mut self,
        spec: &WriteSpec<'_>,
        tuple: &[Position],
        columns: &HitColumns<'_>,
    ) -> Result<(), OperatorFault>;
    /// Project a value, interning spellings in the bound file dictionary.
    ///
    /// # Errors
    /// Returns a fault for a missing register, unbound column or invalid text span.
    fn project_hit<'a>(
        &mut self,
        spec: &WriteSpec<'a>,
        col: PrefixOutCol,
        tuple: &[Position],
        columns: &HitColumns<'a>,
        spelling: &'a mut SourceSpelling,
    ) -> Result<CellWord, OperatorFault>;
}
