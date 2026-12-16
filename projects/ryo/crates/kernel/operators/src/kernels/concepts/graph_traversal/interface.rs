//! Graph traversal implemented by the worker over its reusable adjacency and search storage.
use crate::kernels::schema::{Destinations, Endpoints};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

/// Closure, follow and cycles share this contract. An alternative traversal can
/// supply just these operations and the observer selected for the current scan.
pub trait GraphTraversalServicePort<'scan> {
    /// Instrumentation retained by the worker for the whole scan.
    type Kit: Instruments + 'scan;
    /// Observe the item independently of its mutable traversal state.
    fn graph_observer(&self) -> &'scan Self::Kit;
    /// Walk each partition toward the requested destination class.
    ///
    /// # Errors
    /// Returns a fault if the endpoints, partition columns or graph traversal are invalid.
    fn reach(
        &mut self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<(), OperatorFault>;
    /// Find all vertices belonging to nontrivial cycles or self-edges.
    ///
    /// # Errors
    /// Returns a fault if the endpoints cannot be bound or the graph cannot be traversed.
    fn cyclic_vertices(
        &mut self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
