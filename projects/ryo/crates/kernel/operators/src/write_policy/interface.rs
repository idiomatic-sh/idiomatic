//! Select the recorder and checked writes together.
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The same recorded write capability is available on direct and lazy fill paths.
pub trait WritePolicyServicePort: Send + Sync {
    /// Recorder shared by the owner and its write loans.
    type Kit: Instruments;
    /// Borrow the recorder chosen at the composition root.
    fn observer(&self) -> &Self::Kit;
    /// Only the requesting worker's own store can be used for this write.
    type Writer<'a, S>: WorkerWriteServicePort<Store = S> + From<(&'a Self, &'a mut S)> + 'a
    where
        Self: 'a,
        S: Tables + 'a;
}
