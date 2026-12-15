//! Kernel invocation without access to the worker's internal frame.
use super::types::PrefixPassInput;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run::types::{NativeExtent, NodeTable};
#[cfg(test)]
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::{PlanNodeId, RelationInput};
use crate::stops::types::StopAnswer;
use crate::worker_frame::interface::WorkerFrameServicePort;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::types::Presence;

/// Evaluate a prepared graph with worker-local buffers.
///
/// A caller cannot replace the internal frame while tables are live.
///
/// ```compile_fail,E0599
/// use ryo_operators::run::interface::RunServicePort;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn replace<S: WorkerTablesServicePort>(worker: &mut impl RunServicePort<S>) {
///     let _ = worker.frame_mut();
/// }
/// ```
///
/// The public factory does not expose mutable access to retained buffers.
///
/// ```compile_fail,E0277
/// use ryo_operators::run::{factory, types::FileBuffers};
/// use ryo_operators::run_driver::interface::RunDriverServicePort;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn replace<S: WorkerTablesServicePort>(store: S, driver: impl RunDriverServicePort<S>) {
///     let mut worker = factory::new(driver, store, instrumentation::Off);
///     let _ = AsMut::<FileBuffers<S>>::as_mut(&mut worker);
/// }
/// ```
///
/// Having mutable access to a buffer does not make an outside type a worker.
///
/// ```compile_fail,E0277
/// use ryo_operators::run::types::FileBuffers;
/// use ryo_operators::worker_frame::interface::WorkerFrameServicePort;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct Client<S: WorkerTablesServicePort>(FileBuffers<S>);
/// impl<S: WorkerTablesServicePort> AsRef<FileBuffers<S>> for Client<S> {
///     fn as_ref(&self) -> &FileBuffers<S> { &self.0 }
/// }
/// impl<S: WorkerTablesServicePort> AsMut<FileBuffers<S>> for Client<S> {
///     fn as_mut(&mut self) -> &mut FileBuffers<S> { &mut self.0 }
/// }
/// fn require_frame<S: WorkerTablesServicePort, W: WorkerFrameServicePort<S>>() {}
/// fn check<S: WorkerTablesServicePort>() { require_frame::<S, Client<S>>(); }
/// ```
///
/// The catalog and evaluator own the concrete kernel operations. Implementors provide the public call.
///
/// ```compile_fail,E0603
/// use ryo_operators::operator_catalog::collections::operators::span_bounds::item::SpanBoundsItem;
/// ```
///
/// ```compile_fail,E0046
/// use ryo_operators::run::interface::RunServicePort;
/// use ryo_operators::worker_frame::interface::WorkerFrameServicePort;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct MissingRunner;
/// impl<S: WorkerTablesServicePort> RunServicePort<S> for MissingRunner
/// where MissingRunner: WorkerFrameServicePort<S> + AsRef<S> {}
/// ```
pub trait RunServicePort<S: WorkerTablesServicePort>: WorkerFrameServicePort<S> + AsRef<S> {
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Make the requested node with the worker’s current inputs, or return its fault.
    ///
    /// # Errors
    /// Returns the evaluation fault when a provider or the requested kernel cannot supply its rows.
    fn run(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &mut impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<(), OperatorFault>;
    /// Evaluate the as-of selection while excluding the caller’s named keys.
    /// The filtered table remains visible to downstream nodes in the current frame.
    /// Use a restricted frame when the same worker also needs the unfiltered answer.
    ///
    /// # Errors
    /// Returns the evaluation fault when the scoped as-of input or kernel fails.
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        inputs: &mut impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<(), OperatorFault>;
    /// Advance `active_epoch` and reset `active_list` in O(1) before collecting surviving rule roots.
    fn begin_active_selection(&mut self);
    /// Activate all `Gate`-reachable frontier syntax prefix matchers for `root` (cached per worker).
    fn activate_root(&mut self, program: &PreparedProgram, root: PlanNodeId);
    /// Run the single-pass syntax prefix scan for all matchers previously activated via `activate_root`.
    fn execute_active_pass(
        &mut self,
        program: &PreparedProgram,
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    );

    /// Run the single-pass syntax prefix scan for an explicit slice of active `PlanNodeId`s.
    fn run_prefix_pass(
        &mut self,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    );

    /// O(1) stop check returning `Presence::Present` iff `node` is proved empty by `PrefixScratch`.
    /// For deferred `Pending*` tree patterns with tiny anchors (`<= LAZY_STOP_ANCHOR_LIMIT`), evaluates
    /// lazily on demand and caches the result so dead rules short-circuit inside the stop policy.
    fn is_known_empty(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Presence;
    /// Lazily materialize `node` from `PrefixScratch` on first demand inside `evaluate_demanded!`.
    ///
    /// # Errors
    /// Returns the projection fault if a selected hit cannot be represented.
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<Option<NodeTable<S::Table>>, OperatorFault>;
    /// Consult this worker's early-stop policy before pulling producers.
    fn stopped<P, R>(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &mut P,
        resources: &mut R,
    ) -> StopAnswer
    where
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;

    /// Inspect the active frame from unit tests within this crate.
    #[cfg(test)]
    fn frame(&self) -> &FileBuffers<S>;
    /// Seed the worker's private frame for a unit test.
    #[cfg(test)]
    fn frame_mut(&mut self) -> &mut FileBuffers<S>;
    /// Check that the selected driver and worker storage are paired.
    #[cfg(test)]
    fn split_frame(&mut self) -> (&impl RunDriverServicePort<S>, &mut FileBuffers<S>);
}

/// Only the retained buffers and the worker that owns them share this implementation.
pub(crate) trait FrameOwner<S: WorkerTablesServicePort> {
    /// Lend the existing frame to read-only operations.
    fn frame_ref(&self) -> &FileBuffers<S>;
    /// Lend the existing frame exclusively during an update.
    fn frame_mut(&mut self) -> &mut FileBuffers<S>;
}
