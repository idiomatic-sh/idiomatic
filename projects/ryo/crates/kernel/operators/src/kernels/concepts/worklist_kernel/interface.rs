//! Propagate state transitions from roots over the supplied lattice.
use crate::kernels::concepts::traversal_binding::types::QueueLoan;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Propagate state transitions from roots over the supplied lattice.
pub trait WorklistKernelSessionServicePort<'scan> {
    /// The recorder selected for the active worker.
    type Kit: Instruments + 'scan;
    /// Measure the complete item before resolving the input schemas.
    fn recorder(&self) -> &'scan Self::Kit;

    /// Propagate state transitions from roots over the supplied lattice.
    ///
    /// # Errors
    /// Reject incompatible shapes, invalid state orders and duplicate transition ranks.
    fn write_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        lattice_shape: &Shape,
    ) -> Result<(), OperatorFault>;
}

/// Bind a paired scan, an independent lattice and one worker's retained queue.
pub trait WorklistKernelServicePort: Clone + Send + Sync {
    /// Shared worker selection for this traversal.
    type Policy;
    /// Borrow the configured policy for one scan.
    fn propagation_policy(&self) -> &Self::Policy;
    /// Keep the worker's recorder as the observer for the complete item.
    type Session<'a, C, K>: WorklistKernelSessionServicePort<'a>
        + From<(&'a Self::Policy, QueueLoan<'a, C, K>)>
        + 'a
    where
        Self: 'a,
        C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
        K: TableColumnsServicePort + 'a;
}
