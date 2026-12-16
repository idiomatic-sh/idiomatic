//! Select a dispatch type once for all of this worker's file and table borrows.
use super::types::UnaryScratch;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort as CaptureDictionary;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;

/// Borrow the policy selected for the worker's projection operations.
pub trait ProjectionBinding: AsRef<Self::Output> {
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

/// The configured worker determines how a scan is constructed over live resources.
pub trait UnaryBindingServicePort:
    Sized + GroupWorkerServicePort<Groups: ProjectionBinding> + ObservationServicePort
{
    /// Dictionary strategy selected before opening a file.
    type Dictionary: CaptureDictionary;
    /// Source occurrence strategy selected before opening a file.
    type Occurrences: OccurrenceSink;
    /// Borrow the worker's dictionary strategy.
    fn capture_dictionary(&self) -> &Self::Dictionary;
    /// Borrow the worker's source matching strategy.
    fn occurrence_sink(&self) -> &Self::Occurrences;
    /// Graph index, seeded walk and component edge loans chosen for this worker.
    type Graph: GraphIndexBindingServicePort;
    /// Reuse the selected binding across graph scans.
    fn graph_reads(&self) -> &Self::Graph;

    /// Each dispatch owns one exclusive file, writer and scratch loan.
    type Dispatch<'scan, Source, File, Writer>: UnaryDispatchServicePort<Writer = Writer>
        + From<(
            &'scan Self,
            &'scan Source,
            &'scan mut File,
            &'scan mut Writer,
            UnaryScratch<'scan>,
        )> + 'scan
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}
