//! Retain an opened pair and the worker's reusable traversal buffers.
use super::interface::OrderedDfsKernelServicePort;
use super::service::OrderedDfsKernelService;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Borrow the worker's existing traversal storage for the lifetime of the pair.
pub(crate) fn new<'a, S>(
    session: S,
    walk: &'a mut Walk,
) -> impl OrderedDfsKernelServicePort<'a, Kit = S::Kit> + 'a
where
    S: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
{
    OrderedDfsKernelService::new(session.recorder(), session, walk)
}
