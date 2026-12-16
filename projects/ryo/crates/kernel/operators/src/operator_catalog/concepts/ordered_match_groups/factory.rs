//! Select ordered group matching before any readers are opened.
use super::interface::OrderedMatchGroupsServicePort;
use super::service::OrderedMatchGroupsService;
use super::service::OrderedPairService;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMatchKeysServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use instrumentation::Instruments;

/// Use the supplied observer for ordered matching and column projections.
pub fn new<I, K>(
    instruments: I,
    merger: K,
) -> impl OrderedMatchGroupsServicePort + ObservationServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    K: OrderedMatchKeysServicePort + Clone + Send + Sync,
{
    OrderedMatchGroupsService::new(instruments, merger)
}

/// Retain the worker's selected merger and recorder until the pair is released.
pub(super) fn bind<'a, 'scan, I, K, S>(
    kit: &'a I,
    merger: &'a K,
    session: &'a mut S,
) -> impl OrderedPairServicePort + 'a
where
    I: Instruments,
    K: OrderedMatchKeysServicePort,
    S: ColumnsServicePort<'scan, 0, Right = <S as ColumnsServicePort<'scan, 0>>::Left>,
{
    OrderedPairService::new(kit, merger, session)
}
