//! Select graph reads independently of the physical source.
use crate::kernels::concepts::component_edges::interface::ComponentEdgesServicePort;
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select reader loans once for the worker, independently of the current physical table.
pub(crate) trait GraphReadBindingServicePort: ObservationServicePort {
    /// The returned cursors can live beyond the exclusive index loan.
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r>: GraphIndexServicePort<Cursor = T::Cursor<'r>>
        + From<(&'a Self, &'r T, &'a mut GraphScratch)>
    where
        Self: 'a;
    /// Cycle detection only needs an ordered stream of edges.
    type Edges<'a, T: TableColumnsServicePort + 'a>: ComponentEdgesServicePort
        + From<(&'a Self, &'a T)>
    where
        Self: 'a;
}
