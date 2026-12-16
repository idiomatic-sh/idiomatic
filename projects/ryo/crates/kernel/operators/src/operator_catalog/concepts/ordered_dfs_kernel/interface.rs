//! Visit roots and edges in the requested depth-first order.
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Visit roots and edges in the requested depth-first order.
pub trait OrderedDfsKernelSessionServicePort<'a> {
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

/// Select ordered traversal once, before the worker sees its first input.
pub trait OrderedDfsKernelServicePort: Clone + Send + Sync {
    /// Observer chosen for this traversal independently of column access.
    type Kit: Instruments;
    /// Borrow the recorder shared by all sessions of this worker.
    fn observer(&self) -> &Self::Kit;
    /// Open the selected implementation on one borrowed pair and frontier.
    type Session<'a, C>: OrderedDfsKernelSessionServicePort<'a, Kit = Self::Kit>
        + From<(&'a Self, OrderedLoan<'a, C>)>
        + 'a
    where
        Self: 'a,
        C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a;
}
