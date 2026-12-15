//! Open a measured worker from the graph assembled by the composition root.
use super::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Run-wide factory for the worker-local service graph.
#[derive(Clone)]
pub(super) struct TablesService<F, R, I> {
    /// Builds the worker graph on the calling worker’s thread.
    open: F,
    /// Opens the same shared block reader used by each worker.
    inspect: R,
    /// Measures the complete worker lifecycle entry.
    instruments: I,
}
impl<F, R, I: Instruments> TablesService<F, R, I> {
    /// Bind the run-wide constructor and recorder.
    pub(super) fn new(open: F, inspect: R, instruments: I) -> Self {
        Self {
            open,
            inspect,
            instruments,
        }
    }
}
impl<F, R, I: Instruments, S: WorkerTablesServicePort, V> TablesServicePort
    for TablesService<F, R, I>
where
    F: Fn(WorkerShare) -> S + Sync,
    R: Fn(&S::Packed) -> V + Sync,
    V: StoredReadServicePort + 'static,
{
    type Store = S;
    fn packed<'a>(
        &self,
        packed: &'a S::Packed,
    ) -> impl StoredReadServicePort + 'a + use<'a, F, R, I, S, V>
    where
        Self: 'a,
    {
        (self.inspect)(packed)
    }
    fn worker(&self, share: WorkerShare) -> S {
        self.instruments
            .measure(StorePoint::FactoryWorker.into(), || (self.open)(share))
    }
}
