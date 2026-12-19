//! Commit or discard the output of a lazy worker.
use super::types::WrittenTable;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operator_catalog::errors::OperatorFault;

/// Complete one write, returning partially written tables to their owning store on failure.
pub trait WorkerOutputServicePort: ProjectionWriterServicePort {
    /// Finished output retained by the worker.
    type Table;
    /// Leave an empty output unallocated when the caller can publish it logically.
    ///
    /// # Errors
    /// Propagate the kernel fault after returning any partially written output to its store.
    fn finish_lazy(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<WrittenTable<Self::Table>, OperatorFault>;
    /// Supply a physical table even when no rows were emitted.
    ///
    /// # Errors
    /// Propagate the kernel fault after returning any partially written output to its store.
    fn finish_lazy_table(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault>;
}
