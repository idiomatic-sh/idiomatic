//! Worker frame operations that do not expose mutable store access.
use crate::run::types::{FrameColoring, NodeRows, NodeTable, RunCounts, WordBindingSlot};
use crate::steps::types::PlanNodeId;
use crate::worker_write::interface::WorkerWriteServicePort;
use ryo_table::table::types::WordMap;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::ops::DerefMut;

/// Own one worker's table store and control access to its request and file frames.
pub trait WorkerFrameServicePort<S: WorkerTablesServicePort> {
    /// Lend the selected store's writes without transferring ownership or bypassing word binding.
    ///
    /// ```
    /// use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
    /// use ryo_operators::frame_owner::factory;
    /// use ryo_operators::worker_write::interface::WorkerWriteServicePort;
    /// use ryo_table::{worker_tables::interface::WorkerTablesServicePort, table::schema::Shape};
    /// fn prepare<S: WorkerTablesServicePort>(store: S, shape: &Shape) -> S::Prepared {
    ///     let mut owner = factory::new(store, instrumentation::Off);
    ///     owner.writes().prepare(shape)
    /// }
    /// ```
    ///
    /// The worker never exposes a mutable store reference.
    /// ```compile_fail,E0599
    /// use ryo_operators::frame_owner::factory;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort>(store: S, other: &mut S) {
    ///     let mut owner = factory::new(store, instrumentation::Off);
    ///     std::mem::swap(owner.as_mut(), other);
    /// }
    /// ```
    ///
    /// A different store cannot be substituted under live worker tables.
    /// ```compile_fail,E0308
    /// use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
    /// use ryo_operators::frame_owner::factory;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort>(store: S, other: &mut S) {
    ///     let mut owner = factory::new(store, instrumentation::Off);
    ///     std::mem::swap(owner.writes(), other);
    /// }
    /// ```
    ///
    /// Even with the write port in scope callers cannot rebind a validated fill.
    /// ```compile_fail,E0599
    /// use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
    /// use ryo_operators::frame_owner::factory;
    /// use ryo_operators::worker_write::interface::WorkerWriteServicePort;
    /// use ryo_table::{worker_tables::interface::WorkerTablesServicePort, table::types::WordMap};
    /// fn rebind<S: WorkerTablesServicePort>(store: S, slot: &S::Validated, map: WordMap) {
    ///     let mut owner = factory::new(store, instrumentation::Off);
    ///     owner.writes().bind_words(slot, map);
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
    /// Inherit slot coloring and protections while isolating output rows.
    /// Release temporary tables and restore the caller's slots, coloring and
    /// protections on return or unwind, including nested restrictions.
    /// Changes to request-wide seeds and prepared bindings persist. Invalidated
    /// stop decisions cannot be reused when returning to the caller.
    /// Hold the returned guard for the full duration of the restricted run.
    /// Dropping the guard restores its original worker at the same nesting
    /// depth, including during unwinding. Leaking or displacing an inner guard
    /// leaves that worker restricted and forfeits the suspended caller's state.
    /// Enclosing guards cannot restore over that restriction. A replacement
    /// worker keeps its own tables and never receives the original handles.
    #[must_use = "hold the guard until the restricted run finishes"]
    fn restricted_frame<'a>(&'a mut self) -> impl DerefMut<Target = Self> + 'a
    where
        S: 'a;
    /// Offer a one-shot write only if this slot still needs its word map.
    /// Build the map after receiving the write so a bound slot needs no work.
    fn word_slot<'a>(
        &'a mut self,
        slot: &'a S::Validated,
    ) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        S: 'a;
}
