//! Graph traversal implemented by the worker over its reusable adjacency and search storage.
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

/// A unary invocation borrowing the worker's graph buffers for one operation.
pub(crate) struct GraphTraversalService<'a, Session> {
    /// Already-selected unary source, writer, and instrumentation.
    pub(crate) session: &'a mut Session,
    /// Exclusive graph storage until the item finishes.
    pub(crate) scratch: &'a mut GraphScratch,
}

/// Graph traversal implemented by the worker over its reusable adjacency and search storage.
pub(crate) trait GraphTraversalServicePort {
    /// Walk each partition toward the requested destination class.
    fn reach(
        &mut self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<(), OperatorFault>;
    /// Find all vertices belonging to nontrivial cycles or self-edges.
    fn cyclic_vertices(
        &mut self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
