//! Bind the worker frame and lend its storage to the kernel.
use super::types::{FrameLoan, FrameView};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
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
    fn view(&self) -> FrameView<'_, Self::Store>;
    /// Lend the frame exclusively without exposing mutable access at the public boundary.
    fn lend(&mut self) -> FrameLoan<'_, Self::Store>;
}
