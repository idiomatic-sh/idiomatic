//! Bind the selected worker constructor to the run's instruments.
use super::service::TablesService;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Share the configured worker constructor across the run.
pub(crate) fn new<F, S, R, V>(
    open: F,
    inspect: R,
    kit: impl Instruments,
) -> impl TablesServicePort<Store = S> + Clone + Send
where
    F: Fn(WorkerShare) -> S + Clone + Sync + Send,
    S: WorkerTablesServicePort,
    R: Fn(&S::Packed) -> V + Clone + Send + Sync,
    V: StoredReadServicePort + 'static,
{
    TablesService::new(open, inspect, kit)
}
