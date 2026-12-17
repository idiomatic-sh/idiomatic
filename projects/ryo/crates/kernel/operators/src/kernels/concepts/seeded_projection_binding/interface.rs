//! Select a projection session for each graph loan.
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::seeded_projection::interface::SeededProjectionServicePort;
use crate::kernels::schema::GraphScratch;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Bind the selected recorder to a seeded projection for the duration of its worker loan.
pub trait SeededProjectionBindingServicePort: Clone + Send + Sync {
    /// Instrumentation supplied by the composition root.
    type Kit: Instruments;
    /// Recorder shared by each borrowed session.
    fn observer(&self) -> &Self::Kit;
    /// Open a seeded projection without choosing collaborators during the operation.
    type Session<'a, D, G, C, S>: SeededProjectionServicePort<Table = S::Table>
        + From<(
            &'a Self,
            &'a D,
            &'a G,
            &'a GraphColumns<C, G::State>,
            &'a mut GraphScratch,
            &'a mut S,
            S::Writer,
        )> + 'a
    where
        Self: 'a,
        D: TableColumnsServicePort + 'a,
        G: GraphIndexBindingServicePort + 'a,
        C: ColumnReadServicePort + 'a,
        S: Tables + 'a;
}
