//! Graph traversal implemented by the worker over its reusable adjacency and search storage.
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

/// Graph traversal implemented by the worker over its reusable adjacency and search storage.
pub(crate) trait GraphTraversalServicePort {
    /// Walk each partition toward the requested destination class.
    fn reach(
        &mut self,
        scratch: &mut GraphScratch,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<(), OperatorFault>;
    /// Find all vertices belonging to nontrivial cycles or self-edges.
    fn cyclic_vertices(
        &mut self,
        scratch: &mut GraphScratch,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
