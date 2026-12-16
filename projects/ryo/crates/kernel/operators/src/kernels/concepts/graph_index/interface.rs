//! Build the adjacency index while keeping the cursors tied to the source.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::GraphFault;
use crate::kernels::schema::{Destinations, Endpoints};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

/// Share opened columns between partition indexing and the walk.
pub(crate) trait GraphIndexServicePort {
    /// Column cursor borrowed from the selected reader.
    type Cursor: ColumnReadServicePort;
    /// Open and index the declared partition and endpoint columns in encounter order.
    fn index_graph(
        self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<GraphColumns<Self::Cursor>, GraphFault>;
}
