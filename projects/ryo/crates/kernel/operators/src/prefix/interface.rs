//! Operations that evaluate a prepared syntax prefix.

use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix_file::interface::PrefixFileServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::WorkerStorage;

use crate::run::concepts::prefix_eval::interface::PrefixEvalServicePort;
use crate::run::types::FileBuffers;
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
/// Dispatch direct materialization for the active prefix.
pub trait PrefixServicePort: Clone + Send + Sync {
    /// Whether `program` contains at least one compiled kind-dispatched syntax prefix matcher.
    #[must_use = "Check whether any prefix matchers exist before running a prefix pass."]
    fn has_matchers(&self, program: &PreparedProgram) -> Presence;

    /// Number of deduplicated prefix matchers compiled into `program`.
    #[must_use = "Inspect compiled matcher count for diagnostics or verification."]
    fn compiled_matcher_count(&self, program: &PreparedProgram) -> Count;

    /// Number of `PlanNodeId`s bound to a syntax prefix matcher in `program`.
    #[must_use = "Inspect compiled prefix node count for diagnostics or verification."]
    fn compiled_node_count(&self, program: &PreparedProgram) -> Count;

    /// Advance `active_epoch` and reset `active_list` in O(1) before collecting surviving rule roots.
    fn begin_active_selection<T, Prepared>(&self, buffers: &mut WorkerStorage<T, Prepared>);
    /// Activate all `Gate`-reachable frontier syntax prefix matchers for `root` (cached per worker).
    fn activate_root<T, Prepared>(
        &self,
        buffers: &mut WorkerStorage<T, Prepared>,
        program: &PreparedProgram,
        root: PlanNodeId,
    );
    /// Select explicit matchers for the next syntax pass.
    fn activate_nodes<T, Prepared>(
        &self,
        buffers: &mut WorkerStorage<T, Prepared>,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
    );
    /// Selected fused scanner.
    type Eval: PrefixEvalServicePort;
    /// Borrow the scanner sharing this worker's matcher and union policies.
    fn evaluation(&self) -> &Self::Eval;

    /// Select the file implementation before probing or publishing any node.
    type File<'a, S, D, R>: PrefixFileServicePort<Table = S::Table>
        + From<(&'a Self, &'a mut FileBuffers<S>, &'a D, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        D: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
