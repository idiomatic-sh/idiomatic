//! Lend paired columns to the current kernel.
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use instrumentation::Instruments;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select the column operations once per step, including its statically sized auxiliary readers.
pub trait PairedBindingServicePort {
    /// Ordered pairing policy selected before either reader is borrowed.
    type Matcher: OrderedMatchGroupsServicePort;
    /// The recorder chosen for paired operations can differ from the matcher recorder.
    type PairKit: Instruments;
    /// Both policies remain bound to one worker throughout a scan.
    type Policy;
    /// Borrow the policy selected for this execution.
    fn pair_policy(&self) -> &Self::Policy;
    /// Bind these policies to independent readers and the exclusive sink for one operation.
    type Pair<'a, L, R, W, const N: usize>: PairedColumnsServicePort<
            'a,
            N,
            Left = L,
            Right = R,
            Writer = W,
            Matcher = Self::Matcher,
            Kit = Self::PairKit,
        > + From<(&'a Self::Policy, &'a L, &'a R, [&'a R; N], &'a mut W)>
        + 'a
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + 'a;
}
