//! Kernel invocation without access to the worker's internal frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixSelectionServicePort;
use crate::prefix::interface::PrefixServicePort;
#[cfg(test)]
use crate::run::types::FileBuffers;
#[cfg(test)]
use crate::run::types::TestFrame;
#[cfg(test)]
use crate::run_driver::interface::RunDriverServicePort;
use crate::worker_frame::interface::WorkerFrameServicePort;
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
///     let mut worker = factory::new(driver, store, instrumentation::Off);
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
///     let mut worker = factory::new(driver, store, instrumentation::Off);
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
    /// A simultaneous loan of the worker, input source and file resources.
    type File<'a, P, R>: FileRunServicePort<Table = S::Table>
        + From<(&'a mut Self, &'a mut P, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    /// Borrow the selected scanner and this worker's matcher state together.
    fn selection(&mut self) -> impl PrefixSelectionServicePort + '_;
    /// Inspect the active frame from unit tests within this crate.
    #[cfg(test)]
    fn frame(&self) -> &FileBuffers<S>;
    /// Seed the worker's private frame for a unit test.
    #[cfg(test)]
    fn frame_mut(&mut self) -> &mut FileBuffers<S>;
    /// Check that the selected driver and worker storage are paired.
    #[cfg(test)]
    fn split_frame(&mut self) -> TestFrame<'_, impl RunDriverServicePort<S>, S>;
}
