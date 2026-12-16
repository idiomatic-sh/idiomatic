//! Bind a selected grouping implementation to an active reader pair.
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;

/// Select ordered matching once for a worker and lend it the active pair for a scan.
pub trait OrderedMatchGroupsServicePort {
    /// Borrow the readers and writer already chosen for this step.
    fn bind<'a, 'scan, S>(&'a self, session: &'a mut S) -> impl OrderedPairServicePort + 'a
    where
        S: ColumnsServicePort<'scan, 0, Right = <S as ColumnsServicePort<'scan, 0>>::Left>;
}

impl<M: OrderedMatchGroupsServicePort> OrderedMatchGroupsServicePort for &M {
    fn bind<'a, 'scan, S>(&'a self, session: &'a mut S) -> impl OrderedPairServicePort + 'a
    where
        S: ColumnsServicePort<'scan, 0, Right = <S as ColumnsServicePort<'scan, 0>>::Left>,
    {
        M::bind(*self, session)
    }
}
