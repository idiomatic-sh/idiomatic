//! Visit roots and edges in the requested depth-first order.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use ryo_table::table::schema::Shape;

/// Visit roots and edges in the requested depth-first order.
pub(crate) trait OrderedDfsExecutionServicePort {
    /// Visit roots and edges in the requested depth-first order.
    fn run_ordered_dfs(
        &mut self,
        arguments: &OrderedDfsArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
