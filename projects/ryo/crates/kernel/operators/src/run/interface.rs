//! Kernel invocation without access to the worker's internal frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort;
use crate::file_run::types::FileLoan;
#[cfg(test)]
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
#[cfg(test)]
use crate::run::types::FileBuffers;
use crate::run::types::NativeExtent;
#[cfg(test)]
use crate::run::types::TestFrame;
#[cfg(test)]
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::RelationInput;
use crate::worker_frame::interface::WorkerFrameServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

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
///     let mut worker = factory::new(driver, ryo_operators::frame_owner::factory::new(store, instrumentation::Off, ryo_operators::write_policy::factory::new));
///     let _ = AsMut::<FileBuffers<S>>::as_mut(&mut worker);
/// }
/// ```
///
/// A worker also keeps its internal buffer borrow private.
///
/// ```compile_fail,E0277
/// use ryo_operators::run::{factory, types::FileBuffers};
/// use ryo_operators::run_driver::interface::RunDriverServicePort;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn replace<S: WorkerTablesServicePort>(store: S, driver: impl RunDriverServicePort<S>) {
///     let mut worker = factory::new(driver, ryo_operators::frame_owner::factory::new(store, instrumentation::Off, ryo_operators::write_policy::factory::new));
///     let _ = std::borrow::BorrowMut::<FileBuffers<S>>::borrow_mut(&mut worker);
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
/// impl<S: WorkerTablesServicePort> std::borrow::Borrow<FileBuffers<S>> for Client<S> {
///     fn borrow(&self) -> &FileBuffers<S> { &self.0 }
/// }
/// impl<S: WorkerTablesServicePort> std::borrow::BorrowMut<FileBuffers<S>> for Client<S> {
///     fn borrow_mut(&mut self) -> &mut FileBuffers<S> { &mut self.0 }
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
    /// Observer for the outer request, independent of recursive demand instrumentation.
    type Kit: Instruments;
    /// The operation chosen by this worker for recursive producer demands.
    type Demand<'a, P, R>: FileRunServicePort<Table = S::Table> + 'a
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    /// Bind the frame and recorder before the file factory supplies its two open ports.
    /// The constructor holds the exclusive worker borrow until the demand is dropped.
    fn file<'a, P, R>(
        &'a mut self,
    ) -> impl FnOnce(&'a mut P, &'a mut R) -> FileLoan<'a, Self::Kit, Self::Demand<'a, P, R>> + 'a
    where
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    /// Bind the current file’s extent resolver before selecting any matcher roots.
    fn selection<'a, Resolve>(
        &'a mut self,
    ) -> impl FnOnce(
        Resolve,
    ) -> <Self::Prefix as PrefixServicePort>::Selection<
        'a,
        S::Table,
        S::Prepared,
        Resolve,
    > + 'a
    where
        S: 'a,
        Resolve: FnMut(RelationInput) -> NativeExtent + 'a,
        Self::Prefix: 'a;
    /// Inherit slot coloring and protections while isolating output rows.
    /// Release temporary tables and restore the caller's slots, coloring and
    /// protections on return or unwind, including nested restrictions.
    /// Changes to request-wide seeds and prepared bindings persist. Invalidated
    /// stop decisions cannot be reused when returning to the caller.
    /// Hold the returned guard for the full duration of the restricted run.
    /// Saved slots stay with their store. The loan controls when they are
    /// restored and cannot expose a mutable reference to its worker. Forgetting
    /// an inner loan leaves the worker restricted even after the outer loan ends.
    ///
    /// ```compile_fail,E0614
    /// use ryo_operators::run::interface::RunServicePort;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort, W: RunServicePort<S>>(worker: &mut W, other: &mut W) {
    ///     let mut loan = worker.restricted_frame();
    ///     std::mem::swap(&mut *loan, other);
    /// }
    /// ```
    #[must_use = "hold the loan until the restricted run finishes"]
    fn restricted_frame<'a>(
        &'a mut self,
    ) -> impl RunServicePort<S, Prefix = Self::Prefix, Kit = Self::Kit> + 'a
    where
        S: 'a;
    /// Inspect the active frame from unit tests within this crate.
    #[cfg(test)]
    fn frame(&self) -> &FileBuffers<S>;
    /// Exercise the worker's selected frame policy in unit tests.
    #[cfg(test)]
    fn frame_owner(&mut self) -> &mut impl FrameOwnerServicePort<Store = S>;
    /// Inspect the worker's private frame for a unit test.
    #[cfg(test)]
    fn frame_mut(&mut self) -> &mut FileBuffers<S>;
    /// Check that the selected driver and worker storage are paired.
    #[cfg(test)]
    fn split_frame(&mut self) -> TestFrame<'_, impl RunDriverServicePort<S>, S>;
}
