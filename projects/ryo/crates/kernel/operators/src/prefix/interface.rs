//! Operations that evaluate a prepared syntax prefix.

use super::types::PrefixScratch;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix_file::interface::PrefixFileServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::WorkerStorage;

use crate::prefix_pass::interface::PrefixPassServicePort;
use crate::run::types::FileBuffers;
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

    /// Borrow the prefix policy with this worker's matcher state.
    type Selection<'a, T: 'a, P: 'a>: PrefixSelectionServicePort
        + From<(&'a Self, &'a mut WorkerStorage<T, P>)>
        + 'a
    where
        Self: 'a;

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

/// Select roots on a single worker and consume the selection in one pass.
pub trait PrefixSelectionServicePort: Sized {
    /// Reset the active roots without clearing the per-program matcher cache.
    fn begin_active_selection(&mut self);
    /// Activate the matchers reachable from this root.
    fn activate_root(&mut self, program: &PreparedProgram, root: PlanNodeId);
    /// Supply just the active node list for this pass.
    fn activate_nodes(&mut self, program: &PreparedProgram, active_nodes: &[PlanNodeId]);
    /// The pass owns its resolver until the scan finishes.
    type Pass<F>: PrefixPassServicePort + From<(Self, F)>
    where
        F: FnMut(RelationInput) -> NativeExtent;
}

/// The worker owns the optional matcher state across files in one request.
pub(crate) trait PrefixStorageServicePort {
    /// Inspect existing state without allocating on a cold worker.
    fn prefix_ref(&self) -> Option<&PrefixScratch>;
    /// Initialize only when an actual matcher needs storage.
    fn prefix_mut(&mut self) -> &mut PrefixScratch;
    /// Invalidate file-local results while retaining matcher plans.
    fn clear_prefix_file(&mut self);
    /// Reclaim surplus file-local capacity at the end of a file.
    fn end_prefix_file(&mut self);
    /// Discard cached matcher plans at a request boundary.
    fn clear_prefix_request(&mut self);
}
