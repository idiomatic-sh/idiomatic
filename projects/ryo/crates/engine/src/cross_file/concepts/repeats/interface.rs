//! The `repeats` contract.

use super::types::EvaluatedMemo;
use super::types::MemoAdmission;
use super::types::MemoCandidate;
use super::types::NodeReuseCandidate;
use rustc_hash::FxHashSet;
use ryo_operators::FileBuffers;
use ryo_operators::PlanNodeId;
use ryo_operators::PreparedProgram;
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub(crate) trait RepeatsServicePort: Send + Sync {
    /// Offers a freshly evaluated table to the group memo and counts accepted entries.
    fn admit_evaluation<S>(
        &self,
        memo: &mut EvaluatedMemo<S>,
        buffers: &mut FileBuffers<S>,
        candidate: &MemoCandidate<'_, S>,
    ) -> MemoAdmission
    where
        S: Tables;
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
        carried_nodes: &FxHashSet<PlanNodeId>,
    ) -> Vec<NodeReuseCandidate>;
}
