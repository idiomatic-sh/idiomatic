//! Bind caller-selected dependencies behind the component contract.
use super::interface::ColumnsServicePort;
use super::service::ColumnsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Borrow all inputs and the writer until the operation finishes.
pub(crate) fn new<'scan, M, G, L, R, W, const N: usize>(
    matcher: &'scan M,
    groups: &'scan G,
    left: &'scan L,
    right: &'scan R,
    related: [&'scan R; N],
    writer: &'scan mut W,
) -> impl ColumnsServicePort<'scan, N, Left = L, Right = R, Writer = W, Matcher = M> + 'scan
where
    G: RowGroupsServicePort,
    M: OrderedMatchGroupsServicePort + ObservationServicePort,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
{
    ColumnsService::new(
        matcher.operation_observer(),
        matcher,
        groups,
        left,
        right,
        related,
        writer,
    )
}
