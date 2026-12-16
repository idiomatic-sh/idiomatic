//! A frame implementation can lend its buffers to the kernel without exposing them to clients.
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Shared access to the kernel's current table handles.
#[derive(Debug)]
pub struct FrameView<'a, S: WorkerTablesServicePort>(pub(crate) &'a FileBuffers<S>);

impl<'a, S: WorkerTablesServicePort> From<&'a FileBuffers<S>> for FrameView<'a, S> {
    fn from(frame: &'a FileBuffers<S>) -> Self {
        Self(frame)
    }
}

/// Exclusive access for one file, prefix selection or frame restriction.
///
/// A session can reborrow a loan without exchanging storage between workers.
///
/// ```
/// use ryo_operators::frame_owner::types::FrameLoan;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn reborrow<'a, S: WorkerTablesServicePort>(loan: &'a mut FrameLoan<'_, S>) -> FrameLoan<'a, S> {
///     FrameLoan::from(loan)
/// }
/// ```
///
/// ```compile_fail,E0616
/// use ryo_operators::frame_owner::types::FrameLoan;
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn swap_storage<S: WorkerTablesServicePort>(left: FrameLoan<'_, S>, right: FrameLoan<'_, S>) {
///     std::mem::swap(left.0, right.0);
/// }
/// ```
#[derive(Debug)]
pub struct FrameLoan<'a, S: WorkerTablesServicePort>(pub(crate) &'a mut FileBuffers<S>);

impl<'a, S: WorkerTablesServicePort> From<&'a mut FrameLoan<'_, S>> for FrameLoan<'a, S> {
    fn from(loan: &'a mut FrameLoan<'_, S>) -> Self {
        Self(loan.0)
    }
}
