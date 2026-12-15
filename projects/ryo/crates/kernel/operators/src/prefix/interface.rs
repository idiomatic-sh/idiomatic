//! Operations that evaluate a prepared syntax prefix.

use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::NodeTable;

use crate::run::types::{FileBuffers, NativeExtent, PrefixPassInput};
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

    /// Advance `active_epoch` and reset `active_list` in O(1) before collecting surviving rule roots.
    fn begin_active_selection<S>(&self, buffers: &mut FileBuffers<S>)
    where
        S: Tables;
    /// Activate all `Gate`-reachable frontier syntax prefix matchers for `root` (cached per worker).
    fn activate_root<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        program: &PreparedProgram,
        root: PlanNodeId,
    ) where
        S: Tables;
    /// Run the single-pass syntax prefix scan for all matchers previously activated via `activate_root`.
    fn execute_active_pass<S>(
        &self,
        program: &PreparedProgram,
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        buffers: &mut FileBuffers<S>,
    ) where
        S: Tables;

    /// Run the single-pass syntax prefix scan for an explicit slice of active `PlanNodeId`s.
    fn run_prefix_pass<S>(
        &self,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
        buffers: &mut FileBuffers<S>,
    ) where
        S: Tables;

    /// O(1) stop check returning `Presence::Present` iff `node` is proved empty by `PrefixScratch`.
    /// For deferred `Pending*` tree patterns with tiny anchors (`<= LAZY_STOP_ANCHOR_LIMIT`), evaluates
    /// lazily on demand and caches the result so dead rules short-circuit inside `StopsService`.
    fn is_known_empty<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Presence
    where
        S: Tables;
    /// Lazily materialize `node` from `PrefixScratch` on first demand inside `evaluate_demanded!`.
    ///
    /// # Errors
    /// Returns the projection fault if a selected hit cannot be represented.
    fn try_materialize<S>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<S::Table>>, OperatorFault>
    where
        S: Tables;
}

/// Configure a syntax pass for the lookup selected by the caller.
pub trait PrefixBindingsServicePort {
    /// Use the chosen syntax lookup for active scans, deferred probes and materialization.
    fn prefix(
        self,
        lookup: impl ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    ) -> impl PrefixServicePort;
}
