//! Reader handles scoped to the lifetime of a worker and a physical table.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::schema::{Destinations, Endpoints};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table_columns::interface::TableColumnsServicePort;

use super::types::{GraphBuffers, GraphInput, GraphRequest};
use ryo_table::table::errors::TableError;

/// Select a physical graph reader independently of the unary dispatcher.
pub trait GraphReadBindingServicePort: ObservationServicePort {
    /// A reader borrows the worker buffers only until it opens the source columns.
    type Reader<'a, 'r: 'a, T: TableColumnsServicePort + 'r>: GraphReaderServicePort<Cursor = T::Cursor<'r>>
        + From<(&'a Self, &'r T, GraphBuffers<'a>)>
    where
        Self: 'a;
}

/// Resolve graph names and open physical columns for one traversal.
pub trait GraphReaderServicePort {
    /// Cursor borrowing the original table.
    type Cursor: ColumnReadServicePort;
    /// Fill the selected key buffers and return the source cursors in input order.
    ///
    /// # Errors
    /// Return the source error if a column cannot be resolved or read.
    fn read(self, request: GraphRequest<'_>) -> Result<GraphInput<Self::Cursor>, TableError>;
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
