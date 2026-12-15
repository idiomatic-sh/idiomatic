//! Open a measured worker from the graph assembled by the composition root.
use super::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Run-wide factory for the worker-local service graph.
#[derive(Clone)]
pub(super) struct TablesService<F, I> {
    /// Builds the worker graph on the calling worker’s thread.
    open: F,
    /// Measures the complete worker lifecycle entry.
    instruments: I,
}
impl<F, I: Instruments> TablesService<F, I> {
    /// Bind the run-wide constructor and recorder.
    pub(super) fn new(open: F, instruments: I) -> Self {
        Self { open, instruments }
    }
}
impl<F, I: Instruments, S: WorkerTablesServicePort> TablesServicePort for TablesService<F, I>
where
    F: Fn(WorkerShare) -> S + Sync,
{
    type Store = S;
    fn worker(&self, share: WorkerShare) -> S {
        self.instruments
            .measure(StorePoint::FactoryWorker.into(), || (self.open)(share))
    }
}
