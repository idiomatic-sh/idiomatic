//! Commit or discard the output of a lazy worker.
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::operator_catalog::errors::OperatorFault;

/// Complete one write, returning partially written tables to their owning store on failure.
pub(crate) trait WritersServicePort: ProjectionWriterServicePort {
    /// Finished output retained by the worker.
    type Table;
    /// Leave an empty output unallocated when the caller can publish it logically.
    fn finish_lazy(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Option<Self::Table>, OperatorFault>;
    /// Supply a physical table even when no rows were emitted.
    fn finish_lazy_table(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault>;
}
