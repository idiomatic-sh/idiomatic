//! Reader handles scoped to the lifetime of a worker and a physical table.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, ColumnName};
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select reader loans once for the worker, independently of the current physical table.
pub trait GraphIndexBindingServicePort {
    /// Recorder bound to graph indexing and traversal.
    type Kit: Instruments;
    /// Borrow the graph worker's recorder for each loan.
    fn observer(&self) -> &Self::Kit;
    /// Per-build state shared by full publication and seeded projection.
    type State;
    /// The returned cursors can live beyond the exclusive index loan.
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r>: GraphIndexServicePort<Cursor = T::Cursor<'r>, State = Self::State>
        + From<(&'a Self, &'r T, &'a mut GraphScratch)>
    where
        Self: 'a;
    /// Bind one projection sink to the current graph and its cached discoveries.
    type Walk<'a, C: ColumnReadServicePort + 'a, F: FnMut(CellWord)>: SeededWalkServicePort
        + From<(
            &'a Self,
            &'a GraphColumns<C, Self::State>,
            &'a mut GraphScratch,
            F,
        )>
    where
        Self: 'a;
    /// Publish the indexed result through the active worker's writer.
    type Publish<'a, C: ColumnReadServicePort + 'a, W: RowWriteServicePort + 'a>: GraphPublishServicePort
        + From<(
            &'a Self,
            &'a GraphColumns<C, Self::State>,
            &'a mut GraphScratch,
            &'a mut W,
        )>
    where
        Self: 'a;
    /// Cycle detection only needs an ordered stream of edges.
    type Edges<'a, T: TableColumnsServicePort + 'a>: ComponentEdgesServicePort
        + From<(&'a Self, &'a T)>
    where
        Self: 'a;
}

/// Share opened columns between partition indexing and the walk.
pub trait GraphIndexServicePort {
    /// State bound to the returned columns for this invocation.
    type State;
    /// Column cursor borrowed from the selected reader.
    type Cursor: ColumnReadServicePort;
    /// Open and index the declared partition and endpoint columns in encounter order.
    ///
    /// # Errors
    /// Return the column or addressing failure for malformed graphs.
    fn index_graph(
        self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<GraphColumns<Self::Cursor, Self::State>, GraphFault>;
}

/// Publish full reachability or fixed points from one successful index.
pub trait GraphPublishServicePort {
    /// Emit the requested destinations in partition and origin order.
    ///
    /// # Errors
    /// Reject row positions inconsistent with the indexed graph.
    fn write_graph(self, destinations: Destinations) -> Result<(), GraphFault>;
}

/// Lend edges directly without building a partition index.
pub trait ComponentEdgesServicePort {
    /// Validate both endpoint kinds and row bounds before lending each edge once.
    ///
    /// # Errors
    /// Reject missing or incompatible endpoint columns and unaddressable rows.
    fn component_edges(
        self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault>;
}

/// A single projection over the previously indexed graph.
pub trait SeededWalkServicePort {
    /// Emit distinct reachable endpoints in discovery order, including the origin
    /// only through an actual cycle.
    ///
    /// # Errors
    /// Reject partitions or stored row positions inconsistent with the index.
    fn reachable_from(self, partition: &[CellWord], origin: CellWord) -> Result<(), GraphFault>;
}
