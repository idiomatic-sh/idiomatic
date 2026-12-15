//! Bind the selected matcher and the borrowed input and output streams before dispatch.
use super::interface::{ColumnsServicePort, RowWriteServicePort};
use super::service::ColumnsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Keep both readers and the exclusive result writer for the life of this operation.
pub(crate) fn new<'a, M, L, R, W, const N: usize>(
    matcher: &'a M,
    left: &'a L,
    right: &'a R,
    related: [&'a R; N],
    writer: &'a mut W,
) -> impl ColumnsServicePort<'a, N, Left = L, Right = R, Writer = W, Matcher = M> + 'a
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
