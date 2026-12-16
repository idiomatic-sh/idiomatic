//! Retain the worker's driver, indexed destinations, graph scratch and physical writer.
use super::interface::SeededProjectionServicePort;
use super::service::SeededProjectionService;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::schema::GraphScratch;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow the active graph and output resources through completion or refusal.
pub(crate) fn new<'a, I, D, G, C, S>(
    kit: &'a I,
    driver: &'a D,
    graph: &'a G,
    columns: &'a GraphColumns<C, G::State>,
    scratch: &'a mut GraphScratch,
    store: &'a mut S,
    writer: S::Writer,
) -> impl SeededProjectionServicePort<Table = S::Table> + 'a
where
    I: Instruments,
    D: TableColumnsServicePort,
    G: GraphIndexBindingServicePort,
    C: ColumnReadServicePort,
    S: Tables,
{
    SeededProjectionService::new(kit, driver, graph, columns, scratch, store, writer)
}
