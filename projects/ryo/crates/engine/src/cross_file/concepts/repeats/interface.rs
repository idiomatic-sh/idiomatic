//! The `repeats` contract.

use super::types::EvaluatedMemo;
use super::types::MemoAdmission;
use super::types::MemoCandidate;
use super::types::MemoMiss;
use super::types::NodeReuseCandidate;
use super::types::ReusableNodes;
use super::types::{CarriedMemoTable, HostedMemoTable, NodeReuseMemo, ProjectMemoTable, ReuseDeps};
use crate::cross_file::concepts::framing::types::CarriedNodeSet;
use crate::cross_file::concepts::last_reader::types::WorkScope;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort;
use ryo_programs::load::types::Programs;
use ryo_table::table::types::{Count, PopulationEquality, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait RepeatsServicePort: Send + Sync {
    /// Borrow the worker that owns this group's populations.
    type Session<'a, S, W>: From<(&'a Self, &'a W)> + RepeatMemoServicePort<S>
    where
        Self: 'a,
        S: Tables,
        W: WorkerFrameServicePort<S> + AsRef<S> + 'a;
    /// Saturating retained size, including file-only rows.
    fn cell_charge(&self, rows: RowCount, width: Count) -> Count;
    /// Computes per-node dependency bitmasks for all demanded nodes in `plan` rooted at `root`.
    ///
    /// Any non-root demanded node whose mask contains neither `VARIABLE` nor `RESTORED` can safely
    /// be seeded from and stored into [`super::types::NodeReuseMemo`] across requests in the same group.
    fn compute_reusable_nodes(
        &self,
        programs: &Programs,
        rule: RuleOrdinal,
        plan: &PreparedProgram,
        root: PlanNodeId,
        carried_nodes: &CarriedNodeSet,
    ) -> ReusableNodes;
}

/// Memo access borrows the actual worker frame for this group.
pub trait RepeatMemoServicePort<S: Tables> {
    /// Charge and retain the candidate if it fits both budgets.
    fn admit_evaluation(
        &self,
        memo: &mut EvaluatedMemo<S>,

        candidate: &MemoCandidate<'_, S>,
    ) -> MemoAdmission;
    /// Retrieve a previously admitted answer with matching populations.
    ///
    /// # Errors
    /// Returns a memo miss if the retained table cannot be reused.
    fn find_evaluated(
        &self,
        memo: &mut EvaluatedMemo<S>,

        scope: WorkScope,
        inputs: &[CarriedMemoTable<S::Table>],
        project: &[ProjectMemoTable<S::Table>],
        hosted: &[HostedMemoTable<S::Table>],
    ) -> Result<S::Table, MemoMiss>;
    /// Look up a reusable node in this binding and request scope.
    ///
    /// # Errors
    /// Returns a memo miss if the retained table cannot be reused.
    fn reuse_get(
        &self,
        memo: &NodeReuseMemo<S>,

        node: PlanNodeId,
        deps: ReuseDeps,
        scope: WorkScope,
        hosted: &[HostedMemoTable<S::Table>],
    ) -> Result<S::Table, MemoMiss>;
    /// Remember bounded intermediate nodes for later requests in this group.
    fn reuse_remember(
        &self,
        memo: &mut NodeReuseMemo<S>,

        candidates: &[NodeReuseCandidate],
        scope: WorkScope,
        hosted: &[HostedMemoTable<S::Table>],
    );
    /// Compare ordinals and contents in the bound worker store.
    fn hosted_tables_match(
        &self,

        left: &[HostedMemoTable<S::Table>],
        right: &[HostedMemoTable<S::Table>],
    ) -> PopulationEquality;
}
