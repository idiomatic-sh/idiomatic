//! Select a projection independently of the operator's observation policy.
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select the projection loan for a worker retaining this grouping strategy.
pub trait ProjectionBindingServicePort {
    /// The worker supplies its own recorder and access to the selected strategy.
    type Projection<'a, Worker, Source, Writer>: ProjectKernelServicePort
        + From<(&'a Worker, &'a Source, &'a mut Writer)>
    where
        Self: 'a,
        Worker: GroupWorkerServicePort<Groups = Self> + ObservationServicePort + 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}
