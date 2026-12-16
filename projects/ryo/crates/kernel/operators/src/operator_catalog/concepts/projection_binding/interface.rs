//! The projection writer selected before opening any input columns.
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Borrow the policy selected for the worker's projection operations.
pub trait ProjectionBindingServicePort: AsRef<Self::Output> {
    /// The selected writer family.
    type Output: ProjectionOutput;
}

/// Supply the projection implementation for each active source and destination.
pub trait ProjectionOutput {
    /// The writer borrows the grouping and observation policies of the current worker.
    type Writer<'a, Worker, Source, Writer>: ProjectKernelServicePort
        + From<(
            &'a Worker,
            &'a Source,
            &'a mut Writer,
            &'a mut DistinctRows,
            &'a mut Vec<RowNumber>,
        )>
    where
        Self: 'a,
        Worker: GroupWorkerServicePort<Groups: AsRef<Self>> + ObservationServicePort + 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}
