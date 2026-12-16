//! Select a dispatch type once for all of this worker's file and table borrows.
use super::types::UnaryScratch;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_table::table_read::interface::TableReadServicePort;

/// The configured worker determines how a scan is constructed over live resources.
pub trait UnaryBindingServicePort: Sized + GroupWorkerServicePort + ObservationServicePort {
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
