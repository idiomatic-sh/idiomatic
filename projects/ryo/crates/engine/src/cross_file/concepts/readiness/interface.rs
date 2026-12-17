//! The `readiness` contract.

use super::types::ReadinessRequest;
use super::types::ReadinessVerdict;
use crate::completeness::types::IncompleteRead;
use crate::cross_file::types::RequestFile;
use crate::scan::errors::FileRefusal;
use rustc_hash::FxHashSet;
use ryo_language::author::types::FilePath;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::steps::types::PlanNodeId;
use ryo_relations::cells::types::FileId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait ReadinessServicePort: Send + Sync {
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
    ) -> Result<Vec<FileId>, FileRefusal>;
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
        carried_nodes: &FxHashSet<PlanNodeId>,
        incomplete: &[IncompleteRead],
    ) -> Result<(), FileRefusal>;
    /// Inspects project partials, per-file frontiers, syntax rejections, and absent files to
    /// determine whether a rule is withheld or ready to evaluate with its [`IncompleteRead`] set.
    ///
    /// # Errors
    ///
    /// Propagates any per-file [`FileRefusal`] carried in a cut frontier.
    fn prepare_request_readiness<S>(
        &self,
        req: &ReadinessRequest<'_, S>,
    ) -> Result<ReadinessVerdict, FileRefusal>
    where
        S: Tables;
}
