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
#[derive(Debug)]
pub struct FrameLoan<'a, S: WorkerTablesServicePort>(pub(crate) &'a mut FileBuffers<S>);

impl<'a, S: WorkerTablesServicePort> From<&'a mut FrameLoan<'_, S>> for FrameLoan<'a, S> {
    fn from(loan: &'a mut FrameLoan<'_, S>) -> Self {
        Self(loan.0)
    }
}
