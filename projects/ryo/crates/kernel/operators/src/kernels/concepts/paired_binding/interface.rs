//! Lend paired columns to the current kernel.
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select the column operations once per step, including its statically sized auxiliary readers.
pub trait PairedBindingServicePort {
    /// Ordered pairing policy selected before either reader is borrowed.
    type Matcher: OrderedMatchGroupsServicePort + ObservationServicePort;
    /// Both policies remain bound to one worker throughout a scan.
    type Policy;
    /// Borrow the policy selected for this execution.
    fn pair_policy(&self) -> &Self::Policy;
    /// Bind these policies to independent readers and the exclusive sink for one operation.
    type Pair<'a, L, R, W, const N: usize>: ColumnsServicePort<
            'a,
            N,
            Left = L,
            Right = R,
            Writer = W,
            Matcher = Self::Matcher,
            Kit = <Self::Matcher as ObservationServicePort>::Kit,
        > + From<(&'a Self::Policy, &'a L, &'a R, [&'a R; N], &'a mut W)>
        + 'a
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + 'a;
}
