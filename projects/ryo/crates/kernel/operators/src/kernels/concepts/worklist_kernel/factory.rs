//! Borrow a column session, a chosen finite-order implementation and the worker's reusable rows.
use super::interface::WorklistKernelServicePort;
use super::service::WorklistKernelService;
use crate::operator_catalog::collections::operators::worklist::types::WorklistRows;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::worklist_columns::interface::WorklistColumnsServicePort;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Bind the selected readers, order and writer until publication.
pub(crate) fn new<'a, C, L, F>(
    mut columns: C,
    lattice: L,
    traversal: F,
    rows: &'a mut WorklistRows,
) -> impl WorklistKernelServicePort<'a> + 'a
where
    C: WorklistColumnsServicePort<'a> + 'a,
    C::Pair: ColumnsServicePort<'a, 0, Writer: TableWriteServicePort>,
    F: WorklistTraversalServicePort + 'a,
    L: WorklistLatticeServicePort + 'a,
{
    WorklistKernelService::new(columns.pair().recorder(), columns, lattice, traversal, rows)
}
