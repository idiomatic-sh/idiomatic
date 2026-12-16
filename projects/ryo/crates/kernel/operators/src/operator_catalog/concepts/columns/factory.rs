//! Bind the selected matcher and the borrowed input and output streams before dispatch.
use super::interface::{ColumnsServicePort, RowWriteServicePort};
use super::service::ColumnsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;

/// Retain the caller's ordered matcher and its instruments across borrowed column sessions.
pub fn new<M>(matcher: M) -> impl PairedBindingServicePort + Clone + Send + Sync
where
    M: OrderedMatchGroupsServicePort + ObservationServicePort + Clone + Send + Sync,
{
    ColumnsFactory { matcher }
}

/// Matcher shared by paired operations with independently typed readers.
#[derive(Clone)]
struct ColumnsFactory<M> {
    /// Selected before the worker opens the first source.
    matcher: M,
}
impl<M: OrderedMatchGroupsServicePort + ObservationServicePort> PairedBindingServicePort
    for ColumnsFactory<M>
{
    fn paired<'scan, L, R, W, const N: usize>(
        &'scan self,
        left: &'scan L,
        right: &'scan R,
        related: [&'scan R; N],
        writer: &'scan mut W,
    ) -> impl ColumnsServicePort<
        'scan,
        N,
        Left = L,
        Right = R,
        Writer = W,
        Matcher: OrderedMatchGroupsServicePort,
    > + 'scan
    where
        L: TableColumnsServicePort,
        R: TableColumnsServicePort,
        W: RowWriteServicePort,
    {
        ColumnsService::new(
            self.matcher.operation_observer(),
            &self.matcher,
            left,
            right,
            related,
            writer,
        )
    }
}
