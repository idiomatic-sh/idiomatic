//! Worker data loans and kernel invocation.
use super::types::FrameKey;
use super::types::PrefixPassInput;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber, PreparedProgram,
};
pub use crate::run::concepts::resources::interface::{RenderRows, Resources};
use crate::run::types::{
    FactRows, FieldWords, FileBuffers, HeldRows, NativeExtent, RunPhase, TextCarriage,
};
use crate::run::types::{FrameColoring, NodeRows, NodeTable, RunCounts};
use crate::steps::types::{PlanNodeId, RelationInput};
use crate::stops::types::StopAnswer;
use crate::worker_write::interface::WorkerWriteServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::{CellWord, WordMap};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::tree_read::types::Presence;

/// Evaluate a prepared graph with worker-local buffers.
///
/// The catalog and evaluator own the concrete kernel operations. Implementors provide the public call.
///
/// ```compile_fail,E0603
/// use ryo_operators::operator_catalog::collections::operators::span_bounds;
/// ```
///
/// ```compile_fail,E0046
/// struct MissingRunner;
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort> ryo_operators::run::interface::RunServicePort<S> for MissingRunner {}
/// ```
pub trait RunServicePort<S: WorkerTablesServicePort>:
    WorkerFrameServicePort<S> + RunOwner<S> + AsRef<S>
{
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
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault>;
    /// Evaluate the as-of selection while excluding the caller’s named keys.
    ///
    /// # Errors
    /// Returns the evaluation fault when the scoped as-of input or kernel fails.
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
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
    /// lazily on demand and caches the result so dead rules short-circuit inside `StopsService`.
    fn is_known_empty(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Presence;
    /// Lazily materialize `node` from `PrefixScratch` on first demand inside `evaluate_demanded!`.
    ///
    /// # Errors
    /// Returns the projection fault if a selected hit cannot be represented.
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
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
        P: PlanInputs<S>,
        R: Resources;
}

/// Recursively evaluate producers with the execution’s existing frame.
pub trait RunDriverServicePort<S: WorkerTablesServicePort>: Sync {
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Make the requested node with the worker’s current inputs, or return its fault.
    ///
    /// # Errors
    /// Returns the evaluation fault when a provider or the requested kernel cannot supply its rows.
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault>;
    /// Evaluate the as-of selection while excluding the caller’s named keys.
    ///
    /// # Errors
    /// Returns the evaluation fault when the scoped as-of input or kernel fails.
    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault>;
}
/// The rows a run reads besides its own nodes', which the engine holds for the open file.
pub trait PlanInputs<S: WorkerTablesServicePort> {
    /// Semantic tree borrowed from the file owner.
    type TreeReader: TreeLookupServicePort;
    /// Borrow the relation rows or return their original failure.
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table>;
    /// Fill the given relation on its first demanded read.
    ///
    /// # Errors
    /// Returns the provider fault if it cannot populate the demanded rows.
    fn fill(
        &mut self,
        relation: RelationInput,
        demand: &Demand,
        buffers: &mut FileBuffers<S>,
        symbols: &mut Dictionary,
    ) -> Result<(), OperatorFault>;
    /// Read the rows handed off for this frontier.
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table>;
    /// Read rows from a declared host input.
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table>;
    /// Read rows supplied by the invocation.
    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table>;
    /// Read a rule’s bound observation.
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table>;
    /// Borrow the open file’s semantic tree.
    fn tree(&self) -> &FileColumns;
    /// Bound syntax lookup for these columns.
    fn tree_reader(&self) -> &Self::TreeReader;
    /// Report the current file or cross-file phase.
    fn phase(&self) -> RunPhase<'_>;
    /// Borrow the dictionary words identifying kinds.
    fn kind_words(&self) -> &[CellWord];
    /// Read the field names available in this file.
    fn field_words(&self) -> FieldWords<'_>;
    /// Identify the portion of the native tree available to this relation.
    fn native_extent(&self, relation: RelationInput) -> NativeExtent;
    /// Identify kinds carrying text.
    fn text_kinds(&self) -> &[TextCarriage];
}

/// Own one worker's table store and control access to its request and file frames.
pub trait WorkerFrameServicePort<S: WorkerTablesServicePort>: FrameOwner<S> {
    /// Lend the selected store's writes without transferring ownership or bypassing word binding.
    ///
    /// ```
    /// use ryo_operators::{run::interface::WorkerFrameServicePort as _, FileBuffers, worker_write::interface::WorkerWriteServicePort};
    /// use ryo_table::{worker_tables::interface::WorkerTablesServicePort, table::schema::Shape};
    /// fn prepare<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, shape: &Shape) -> S::Prepared {
    ///     worker.writes().prepare(shape)
    /// }
    /// ```
    ///
    /// The worker never exposes a mutable store reference.
    /// ```compile_fail,E0599
    /// use ryo_operators::FileBuffers;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, other: &mut S) {
    ///     std::mem::swap(worker.as_mut(), other);
    /// }
    /// ```
    ///
    /// A different store cannot be substituted under live worker tables.
    /// ```compile_fail,E0308
    /// use ryo_operators::run::interface::WorkerFrameServicePort as _;
    /// use ryo_operators::FileBuffers;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, other: &mut S) {
    ///     std::mem::swap(worker.writes(), other);
    /// }
    /// ```
    ///
    /// Even with the write port in scope callers cannot rebind a validated fill.
    /// ```compile_fail,E0599
    /// use ryo_operators::{run::interface::WorkerFrameServicePort as _, FileBuffers, worker_write::interface::WorkerWriteServicePort};
    /// use ryo_table::{worker_tables::interface::WorkerTablesServicePort, table::types::WordMap};
    /// fn rebind<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, slot: &S::Validated, map: WordMap) {
    ///     worker.writes().bind_words(slot, map);
    /// }
    /// ```
    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan;
    /// The observed worker counters, independent of the installed instruments.
    fn counts(&self) -> RunCounts;
    /// Retrieve the current result with a borrowed view; distinguish zero rows from an unrequested node.
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S>;
    /// Retain a shared handle to the node without copying cells.
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table>;
    /// Seed the request's memo before any kernel reads this node.
    fn seed(&mut self, node: PlanNodeId, value: S::Table);
    /// Install or switch the active [`FrameColoring`] for file-local frame slots.
    /// When an equivalent coloring is already installed, this is a no-op.
    fn set_coloring(&mut self, coloring: FrameColoring);
    /// Release only file-local rows. Worker allocations below soft caps and request-wide constants survive.
    fn ended(&mut self);
    /// Release file-local frame memo, filled relation set, and stop cache without resetting run counters.
    fn clear_file_memo(&mut self);
    /// Release request-wide seeded and constant results, plus per-program node bindings.
    /// Deduplicated `prepared_shapes` and `shape_index` stay cached across requests.
    fn request_ended(&mut self);
    /// Protect carried nodes before deciding any keyed shortcuts.
    fn protect(&mut self, nodes: &[PlanNodeId]);
    /// Release file-local node slots whose static final consumer turn has finished.
    /// Protected nodes and request-wide constants are preserved.
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]);
    /// Temporarily isolate restricted results; release temporary tables before restoring the normal frame.
    fn with_restricted_frame<R>(&mut self, visit: impl FnOnce(&mut Self) -> R) -> R;
    /// Install the worker's word map only on the first whole bind.
    fn bind_words(&mut self, slot: &S::Validated, make: impl FnOnce() -> WordMap);
}

/// Internal bookkeeping performed only by the active evaluation.
pub(crate) trait FrameAccountingServicePort {
    /// An ordinarily evaluated kernel or a gated-empty step counts as one run; an early stop does not.
    fn counted(&mut self, node: PlanNodeId);
    /// Clear temporary frame slots and cached stop entries for a restricted subgraph without marking
    /// those nodes as statically released, leaving all memo slots unpoisoned for later consumers.
    fn clear_temporary_subgraph(&mut self, nodes: &[PlanNodeId]);
}

/// Short-lived internal loans for operators sharing a worker's active execution.
pub(crate) trait FrameAccess<S: WorkerTablesServicePort>: FrameOwner<S> {
    /// Read retained state without transferring any table.
    fn frame(&self) -> &FileBuffers<S>;
    /// Exclusively borrow the active frame.
    fn frame_mut(&mut self) -> &mut FileBuffers<S>;
    /// Split the immutable producer driver from its mutable worker state.
    fn split_frame(&mut self) -> (&impl RunDriverServicePort<S>, &mut FileBuffers<S>)
    where
        Self: RunOwner<S>;
}
impl<S: WorkerTablesServicePort, T: FrameOwner<S>> FrameAccess<S> for T {
    fn frame(&self) -> &FileBuffers<S> {
        self.inspect(FrameKey(()))
    }
    fn frame_mut(&mut self) -> &mut FileBuffers<S> {
        self.borrow_frame(FrameKey(()))
    }
    fn split_frame(&mut self) -> (&impl RunDriverServicePort<S>, &mut FileBuffers<S>)
    where
        Self: RunOwner<S>,
    {
        self.execution(FrameKey(()))
    }
}

/// Sealed access to the worker's internal storage. Public clients use the frame operations.
pub trait FrameOwner<S: WorkerTablesServicePort> {
    /// Read an active frame while retaining ownership.
    fn inspect(&self, key: FrameKey) -> &FileBuffers<S>;
    /// Mutate the active frame, never replacing its table port independently.
    fn borrow_frame(&mut self, key: FrameKey) -> &mut FileBuffers<S>;
}

/// Disjoint driver and frame loans used by kernel execution.
pub trait RunOwner<S: WorkerTablesServicePort> {
    /// Lend the driver and the frame for a single operation.
    fn execution(&mut self, key: FrameKey) -> (&impl RunDriverServicePort<S>, &mut FileBuffers<S>);
}
