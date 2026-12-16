//! Bind the selected matcher and the borrowed input and output streams before dispatch.
use crate::operator_catalog::concepts::columns::interface::{
    ColumnsServicePort, RowWriteServicePort,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

use super::interface::PairedBindingServicePort;

/// Matcher shared by paired operations with independently typed readers.
#[derive(Clone)]
pub(super) struct PairedBindingService<M> {
    /// Selected before the worker opens the first source.
    matcher: M,
}
impl<M: OrderedMatchGroupsServicePort + ObservationServicePort> PairedBindingService<M> {
    /// Retain one matcher for all active pairs.
    pub(super) const fn new(matcher: M) -> Self {
        Self { matcher }
    }
}
impl<M: OrderedMatchGroupsServicePort + ObservationServicePort> PairedBindingServicePort
    for PairedBindingService<M>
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
        crate::operator_catalog::concepts::columns::factory::new(
            &self.matcher,
            left,
            right,
            related,
            writer,
        )
    }
}
