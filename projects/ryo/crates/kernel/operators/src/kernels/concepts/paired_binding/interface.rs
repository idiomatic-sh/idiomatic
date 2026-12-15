//! Lend paired columns to the current kernel.
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
/// Select the column operations once per step, including its statically sized auxiliary readers.
pub(crate) trait PairedBindingServicePort {
    /// Bind the actual reader types, including restricted probes, until publication.
    fn paired<'scan, L, R, W, const N: usize>(
        &'scan self,
        left: &'scan L,
        right: &'scan R,
        related: [&'scan R; N],
        writer: &'scan mut W,
    ) -> impl crate::operator_catalog::concepts::columns::interface::ColumnsServicePort<
        'scan,
        N,
        Left = L,
        Right = R,
        Writer = W,
        Matcher: OrderedMatchGroupsServicePort,
    > + 'scan
    where
        L: ryo_table::table_columns::interface::TableColumnsServicePort,
        R: ryo_table::table_columns::interface::TableColumnsServicePort,
        W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
}
