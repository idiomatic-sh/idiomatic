//! Visit roots and edges in the requested depth-first order.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Visit roots and edges in the requested depth-first order.
pub(crate) trait OrderedDfsKernelServicePort {
    /// Reusable storage owned by this worker.
    type Scratch;
    /// Authored traversal arguments.
    type Arguments;
    /// Visit roots and edges in the requested depth-first order.
    fn write_ordered_dfs(
        &mut self,
        arguments: &Self::Arguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        walk: &mut Self::Scratch,
    ) -> Result<(), OperatorFault>;
}
