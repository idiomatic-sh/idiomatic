//! Graph traversal implemented by the worker over its reusable adjacency and search storage.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Graph traversal implemented by the worker over its reusable adjacency and search storage.
pub(crate) trait GraphTraversalServicePort {
    /// Walk each partition toward the requested destination class.
    fn reach(
        &mut self,
        scratch: &mut crate::kernels::schema::GraphScratch,
        endpoints: crate::kernels::schema::Endpoints<'_>,
        partitions: &[ryo_table::table::types::ColumnName],
        shape: &Shape,
        destinations: crate::kernels::schema::Destinations,
    ) -> Result<(), OperatorFault>;
    /// Find all vertices belonging to nontrivial cycles or self-edges.
    fn cyclic_vertices(
        &mut self,
        scratch: &mut crate::kernels::schema::GraphScratch,
        endpoints: crate::kernels::schema::Endpoints<'_>,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
