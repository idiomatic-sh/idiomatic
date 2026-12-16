//! Borrow the complete worker selection for a single scan.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::schema::SelectScratch;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// One projection over a driver and a previously indexed graph.
pub(crate) trait SeededProjectionServicePort {
    /// The table returned to the active worker.
    type Table;
    /// Finish the writer on success or recycle it on the first traversal fault.
    fn project_seed(self, projection: &SeedProjection<'_>) -> Result<Self::Table, OperatorFault>;
}

/// Bind the file-owned evaluator, reader set and projection state.
pub(crate) trait SelectionWorkerServicePort:
    crate::operator_catalog::concepts::observation::interface::ObservationServicePort
    + crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort
    + crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort
{
    /// Retained selection policy chosen at the edge.
    type Binding: SelectionBindingServicePort;
    /// Selection policy for all projections on this worker.
    fn selection(&self) -> &Self::Binding;
}

/// A worker's selected projection strategies across all paths in a kernel invocation.
pub(crate) trait SelectionPathBindingServicePort {
    /// Borrow one driver, one graph index and the worker's writer for the entire walk.
    type Seeded<'a, D, C, S>: SeededProjectionServicePort<Table = S::Table>
        + From<(
            &'a D,
            &'a GraphColumns<C>,
            &'a mut GraphScratch,
            &'a mut S,
            S::Writer,
        )> + 'a
    where
        D: TableColumnsServicePort + 'a,
        C: ColumnReadServicePort + 'a,
        S: Tables + 'a;
    /// Open paths with exclusive access to this projection's output and scratch.
    type Paths<'scan, S, W, R>: SelectionPathsServicePort
        + From<(
            &'scan Self,
            &'scan [S],
            &'scan mut R,
            &'scan mut W,
            SelectScratch<'scan>,
        )> + 'scan
    where
        Self: 'scan,
        S: TableRead + 'scan,
        W: ProjectionWriterServicePort + 'scan,
        R: FileResourcesServicePort + 'scan;
}
