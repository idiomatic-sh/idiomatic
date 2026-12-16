//! Direct access to both endpoint columns.
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::schema::Endpoints;
use ryo_table::table::schema::Shape;

/// Lend edges directly without building a partition index.
pub(crate) trait ComponentEdgesServicePort {
    /// Validate both endpoint kinds and row bounds before lending each edge once.
    fn component_edges(
        self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault>;
}
