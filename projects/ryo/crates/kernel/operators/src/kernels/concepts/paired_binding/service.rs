//! Bind the selected matcher and the borrowed input and output streams before dispatch.
use super::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Matcher shared by paired operations with independently typed readers.
#[derive(Clone)]
pub(super) struct PairedBindingService<M, G> {
    /// Selected before the worker opens the first source.
    matcher: M,
    /// Distinct membership policy.
    groups: G,
}
impl<G: RowGroupsServicePort, M: OrderedMatchGroupsServicePort + ObservationServicePort>
    PairedBindingService<M, G>
{
    /// Retain one matcher for all active pairs.
    pub(super) const fn new(matcher: M, groups: G) -> Self {
        Self { matcher, groups }
    }
}
impl<G: RowGroupsServicePort, M: OrderedMatchGroupsServicePort + ObservationServicePort>
    PairedBindingServicePort for PairedBindingService<M, G>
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
            &self.groups,
            left,
            right,
            related,
            writer,
        )
    }
}
