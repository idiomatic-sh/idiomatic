//! Bind a selected grouping implementation to an active reader pair.
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;

/// Select ordered matching once for a worker and lend it the active pair for a scan.
pub trait OrderedMatchGroupsServicePort {
    /// The caller may own the grouping policy or lend one for the active scan.
    type Policy;
    /// Return the selected policy without opening any columns.
    fn group_policy(&self) -> &Self::Policy;
    /// The pair borrows both the grouping policy and the already-opened column session.
    type Pair<'a, 'scan, S>: OrderedPairServicePort + From<(&'a Self::Policy, &'a mut S)> + 'a
    where
        Self: 'a,
        'scan: 'a,
        S: PairedColumnsServicePort<
                'scan,
                0,
                Right = <S as PairedColumnsServicePort<'scan, 0>>::Left,
            > + 'a;
}

impl<M: OrderedMatchGroupsServicePort> OrderedMatchGroupsServicePort for &M {
    type Policy = M::Policy;
    fn group_policy(&self) -> &Self::Policy {
        M::group_policy(*self)
    }
    type Pair<'a, 'scan, S>
        = M::Pair<'a, 'scan, S>
    where
        Self: 'a,
        'scan: 'a,
        S: PairedColumnsServicePort<
                'scan,
                0,
                Right = <S as PairedColumnsServicePort<'scan, 0>>::Left,
            > + 'a;
}
