//! Reader handles scoped to the lifetime of a worker and a physical table.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, ColumnName};
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select reader loans once for the worker, independently of the current physical table.
pub(crate) trait GraphIndexBindingServicePort {
    /// The returned cursors can live beyond the exclusive index loan.
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r>: GraphIndexServicePort<Cursor = T::Cursor<'r>>
        + From<(&'a Self, &'r T, &'a mut GraphScratch)>
    where
        Self: 'a;
    /// Bind one projection sink to the current graph and its cached discoveries.
    type Walk<'a, C: ColumnReadServicePort + 'a, F: FnMut(CellWord)>: SeededWalkServicePort
        + From<(&'a Self, &'a GraphColumns<C>, &'a mut GraphScratch, F)>
    where
        Self: 'a;
    /// Cycle detection only needs an ordered stream of edges.
    type Edges<'a, T: TableColumnsServicePort + 'a>: ComponentEdgesServicePort
        + From<(&'a Self, &'a T)>
    where
        Self: 'a;
}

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

/// Lend edges directly without building a partition index.
pub(crate) trait ComponentEdgesServicePort {
    /// Validate both endpoint kinds and row bounds before lending each edge once.
    fn component_edges(
        self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault>;
}

/// A single projection over the previously indexed graph.
pub(crate) trait SeededWalkServicePort {
    /// Emit distinct reachable endpoints in discovery order, including the origin
    /// only through an actual cycle.
    fn reachable_from(self, partition: &[CellWord], origin: CellWord) -> Result<(), GraphFault>;
}
