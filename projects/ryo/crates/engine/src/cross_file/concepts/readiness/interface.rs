//! The `readiness` contract.

use super::types::AdmittedFileIds;
use super::types::CandidatePlaces;
use super::types::LocateCache;
use super::types::ReadinessRequest;
use super::types::ReadinessVerdict;
use crate::completeness::types::IncompleteRead;
use crate::cross_file::concepts::framing::types::{CarriedNodeSet, FileSourceMap};
use crate::cross_file::concepts::joined::types::ShardPaths;
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::types::RequestFile;
use crate::scan::errors::FileRefusal;
use crate::source_read::interface::SourceReadServicePort;
use instrumentation::Instruments;
use ryo_language::author::types::FilePath;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_table::table::schema::Shape;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Operations available to the cross-file coordinator.
pub trait ReadinessServicePort: Send + Sync {
    /// Bind the input store, source and file-local locator cache.
    type Candidates<'a, S, O, L, I>: From<(&'a Self, (&'a S, &'a O), &'a mut LocateCache<L, I>)>
        + CandidateServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        O: SourceReadServicePort + 'a,
        L: Locate + Clone + 'a,
        I: Instruments + 'a;
    /// Bind live handover retention for inspecting per-file cut frontiers during readiness checks.
    type Check<'a, S, R>: From<(&'a Self, &'a R)> + ReadinessCheckServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        R: HandoverRetentionServicePort<S> + 'a;
    /// Validates admitted request paths in order against the sorted project inventory, rejecting
    /// unknown paths (`undeclared path {p}`) and duplicates (`duplicate admitted path`).
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] on an undeclared or duplicate admitted path.
    fn resolve_admitted_paths(
        &self,
        files: &[RequestFile<'_>],
        inventory: &[FilePath],
        inventory_numbers: &[FileId],
    ) -> Result<AdmittedFileIds, FileRefusal>;
    /// Validates every demanded non-carried operator step in `plan` for cross-file scope safety.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] with `project scope is unverified for {op}` when an operator
    /// is unverified in cross-file scope or when `order`/`subtree-class` runs on an uncertain input.
    fn validate_closed_plan(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        carried_nodes: &CarriedNodeSet,
        incomplete: &[IncompleteRead],
    ) -> Result<(), FileRefusal>;
}

/// Evaluates rule readiness against live retained cut frontiers.
pub trait ReadinessCheckServicePort<S: Tables> {
    /// Inspects project partials, per-file frontiers, syntax rejections, and absent files to
    /// determine whether a rule is withheld or ready to evaluate with its [`IncompleteRead`] set.
    ///
    /// # Errors
    ///
    /// Propagates any per-file [`FileRefusal`] carried in a cut frontier.
    fn prepare_request_readiness(
        &self,
        req: &ReadinessRequest<'_, S>,
        shard_paths: &mut ShardPaths<'_>,
    ) -> Result<ReadinessVerdict, FileRefusal>;
}

/// Resolve emitted spans in source order.
pub trait CandidateServicePort<S: Tables> {
    /// Validates and locates every candidate row of `table` according to Decision 22:
    /// rejects reversed spans first (even on candidates discarded by deduplication), tries key spans
    /// in order then subject span, skips spans ending beyond file bytes, and defaults to `(0, 0)`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Answer`] if any span cell has `end < start`.
    fn locate_emit_candidates(
        self,
        table: &S::Table,
        shape: &Shape,
        emit: &BoundEmit,
        file_sources: &FileSourceMap<'_>,
    ) -> Result<CandidatePlaces, FileRefusal>;
}
