//! Bind the worker frame and lend its storage to the kernel.
use super::types::FrameLoan;
use crate::observation::interface::ObservationServicePort;
use crate::run::types::FileBuffers;
use crate::worker_frame::interface::WorkerFrameServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// A frame ready to bind to a compatible kernel. The runner consumes this
/// capability and exposes only the checked worker operations to callers.
pub trait FrameOwnerServicePort:
    ObservationServicePort + WorkerFrameServicePort<Self::Store>
{
    /// The store whose table handles are valid for this frame.
    type Store: WorkerTablesServicePort;
    /// Lend the same backing storage throughout one worker's lifetime.
    fn view(&self) -> FrameLoan<&FileBuffers<Self::Store>>;
    /// Lend the frame exclusively without exposing mutable access at the public boundary.
    fn lend(&mut self) -> FrameLoan<&mut FileBuffers<Self::Store>>;
    /// Isolate file slots while preserving this owner's request-wide seed policy.
    /// Restore the caller's slots, coloring and protections on return or unwind.
    /// Saved slots stay with their store. The loan controls when they are
    /// restored and cannot expose a mutable reference to its worker. Forgetting
    /// an inner loan leaves the worker restricted even after the outer loan ends.
    ///
    /// ```compile_fail,E0614
    /// use ryo_operators::frame_owner::interface::FrameOwnerServicePort;
    /// fn replace<W: FrameOwnerServicePort>(worker: &mut W, other: &mut W) {
    ///     let mut loan = worker.restricted_frame();
    ///     std::mem::swap(&mut *loan, other);
    /// }
    /// ```
    #[must_use = "hold the loan until the restricted run finishes"]
    fn restricted_frame<'a>(
        &'a mut self,
    ) -> impl FrameOwnerServicePort<Store = Self::Store, Kit = Self::Kit> + 'a
    where
        Self::Store: 'a;
}
