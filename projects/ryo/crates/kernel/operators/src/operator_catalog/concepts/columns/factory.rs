//! Bind the selected matcher and the borrowed input and output streams before dispatch.
use super::interface::{ColumnsServicePort, RowWriteServicePort};
use super::service::ColumnsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Borrow all inputs and the writer until the operation finishes.
pub(crate) fn new<'scan, M, L, R, W, const N: usize>(
    matcher: &'scan M,
    left: &'scan L,
    right: &'scan R,
    related: [&'scan R; N],
    writer: &'scan mut W,
) -> impl ColumnsServicePort<'scan, N, Left = L, Right = R, Writer = W, Matcher = M> + 'scan
where
    M: OrderedMatchGroupsServicePort + ObservationServicePort,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
{
    ColumnsService::new(
        matcher.operation_observer(),
        matcher,
        left,
        right,
        related,
        writer,
    )
}
