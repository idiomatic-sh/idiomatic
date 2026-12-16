//! Visit roots and edges in the requested depth-first order.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;

/// Visit roots and edges in the requested depth-first order.
pub trait OrderedDfsKernelServicePort<'a> {
    /// Worker-selected measurement implementation.
    type Kit: Instruments + 'a;
    /// Observe the complete catalog operation on this worker.
    fn recorder(&self) -> &'a Self::Kit;

    /// Visit roots and edges in the requested depth-first order.
    ///
    /// # Errors
    /// Returns a fault for incompatible columns or an invalid traversal order.
    fn write_ordered_dfs(
        &mut self,
        arguments: &OrderedDfsArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
