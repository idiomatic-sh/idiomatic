//! Bind the traversal kernels selected for this worker.
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Each traversal retains its opened columns and exclusive storage until publication.
pub(crate) trait TraversalBindingServicePort: PairedBindingServicePort {
    /// Lend the ordered traversal over the supplied reader pair.
    fn ordered<'a, L, R, W>(
        &'a self,
        roots: &'a L,
        edges: &'a R,
        out: &'a mut W,
        walk: &'a mut Walk,
    ) -> impl OrderedDfsExecutionServicePort + 'a
    where
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a;
    /// Lend the worklist with the order and frontier chosen for this worker.
    fn work_queue<'a, L, R, K, W>(
        &'a self,
        roots: &'a L,
        edges: &'a R,
        out: &'a mut W,
        lattice: &'a K,
        queue: &'a mut WorkQueue,
    ) -> impl WorklistExecutionServicePort + 'a
    where
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        K: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a;
}
