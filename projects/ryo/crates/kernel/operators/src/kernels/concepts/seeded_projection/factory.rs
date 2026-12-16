//! Retain the worker's driver, indexed destinations, graph scratch and physical writer.
use super::interface::{SeededProjectionServicePort, SeededWalkBindingServicePort};
use super::service::SeededProjectionService;
use instrumentation::Instruments;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow the active graph and output resources through completion or refusal.
pub(crate) fn new<'a, I, D, W, S>(
    kit: &'a I,
    driver: &'a D,
    walks: W,
    store: &'a mut S,
    writer: S::Writer,
) -> impl SeededProjectionServicePort<Table = S::Table> + 'a
where
    I: Instruments,
    D: TableColumnsServicePort,
    W: SeededWalkBindingServicePort + 'a,
    S: Tables,
{
    SeededProjectionService::new(kit, driver, walks, store, writer)
}
