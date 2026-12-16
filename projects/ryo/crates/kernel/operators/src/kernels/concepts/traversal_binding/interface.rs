//! Bind the traversal kernels selected for this worker.
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// The worker selects both kernels before borrowing columns or traversal storage.
pub(crate) trait TraversalBindingServicePort: PairedBindingServicePort {
    /// Pair a reader session with this worker's reusable ordered walk.
    type Ordered<'a, C>: OrderedLoanServicePort + From<(C, &'a mut Walk)> + 'a
    where
        C: ColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a;
    /// The lattice can have a different physical reader from either column source.
    type Queue<'a, C, K>: QueueLoanServicePort + From<(C, &'a K, &'a mut WorkQueue)> + 'a
    where
        C: ColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
        K: TableColumnsServicePort + 'a;
}

/// Retain an ordered loan until the selected depth-first kernel consumes it.
pub(crate) trait OrderedLoanServicePort {
    /// Prepare the selected ordered traversal over the borrowed columns.
    fn ordered(self) -> impl OrderedDfsExecutionServicePort;
}

/// Bind an independent lattice to this worklist session.
pub(crate) trait QueueLoanServicePort {
    /// Open the worker's lattice, frontier and row storage for one traversal.
    fn work_queue(self) -> impl WorklistExecutionServicePort;
}
