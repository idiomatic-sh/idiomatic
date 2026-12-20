//! Operations that evaluate a prepared syntax prefix.

use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix_file::interface::PrefixFileServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run::types::WorkerStorage;

use crate::prefix::types::PrefixEpoch;
use crate::prefix_pass::interface::PrefixPassServicePort;
use crate::run::types::NativeExtent;
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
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

    /// Worker-local scratch storage reset between files and requests.
    type Scratch: PrefixScratchServicePort;

    /// Start with no active roots, retaining the worker's per-program matcher cache.
    type Selection<'a, T: 'a, P: 'a, F>: PrefixSelectionServicePort
        + PrefixPassServicePort
        + From<(&'a Self, &'a mut WorkerStorage<T, P>, F)>
        + 'a
    where
        Self: 'a,
        F: FnMut(RelationInput) -> NativeExtent + 'a;

    /// Select the file implementation before probing or publishing any node.
    type File<'a, S, D, R>: PrefixFileServicePort<Table = S::Table>
        + From<(
            &'a Self,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a D,
            &'a mut R,
        )> + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        D: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// Select roots on a single worker and consume the selection in one pass.
pub trait PrefixSelectionServicePort: Sized {
    /// Reset the active roots without clearing the per-program matcher cache.
    fn begin_active_selection(&mut self);
    /// Activate the matchers reachable from this root.
    fn activate_root(&mut self, program: &PreparedProgram, root: PlanNodeId);
    /// Replace the current selection with exactly the supplied nodes, including an empty list.
    fn activate_nodes(&mut self, program: &PreparedProgram, active_nodes: &[PlanNodeId]);
}

/// Reset and advance epoch state on worker-local prefix scratch buffers.
pub trait PrefixScratchServicePort {
    /// Advance the file epoch in constant time except on 32-bit wraparound.
    fn bump_file_epoch(&mut self) -> PrefixEpoch;
    /// Clear per-file prefix state in O(1) without releasing cross-file caches.
    fn clear_file(&mut self);
    /// Clear per-file prefix state and shrink scratch arenas back to soft caps at file end.
    fn end_file_and_shrink(&mut self);
    /// Clear cross-file worker caches (`root_matchers`, `dispatch_cache`) at request end.
    fn clear_request(&mut self);
}
