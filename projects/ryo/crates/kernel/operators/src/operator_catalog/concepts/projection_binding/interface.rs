//! Borrow a projection from the worker that owns its grouping strategy.
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Bind the selected projection to both the active source and the destination.
pub(crate) trait ProjectionBindingServicePort {
    /// Worker state shared across projections.
    type Policy;
    /// Borrow the selected projection policy.
    fn projection_policy(&self) -> &Self::Policy;
    /// Resolve projection behavior before any rows are read.
    type Projection<'a, Source, Writer>: ProjectKernelServicePort
        + From<(&'a Self::Policy, &'a Source, &'a mut Writer)>
    where
        Self: 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}
