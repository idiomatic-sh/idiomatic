//! Borrowed graph reads over the chosen table.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Share opened columns between partition indexing and the walk.
pub(crate) trait GraphIndexServicePort: TableColumnsServicePort {
    /// Open and index the declared partition and endpoint columns in encounter order.
    fn index_graph(
        &self,
        scratch: &mut GraphScratch,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<GraphColumns<Self::Cursor<'_>>, GraphFault>;
    /// Validate both endpoint kinds and row bounds before lending each edge once.
    fn component_edges(
        &self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault>;
}
