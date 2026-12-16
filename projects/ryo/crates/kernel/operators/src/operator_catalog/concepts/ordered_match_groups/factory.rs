//! Select ordered group matching before any readers are opened.
use super::interface::OrderedMatchGroupsServicePort;
use super::service::OrderedMatchGroupsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMatchKeysServicePort;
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
