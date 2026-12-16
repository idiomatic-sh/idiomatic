//! Select ordered group matching before any readers are opened.
use super::interface::OrderedMatchGroupsServicePort;
use super::service::OrderedMatchGroupsService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;

/// Use the supplied observer for ordered matching and column projections.
pub fn new<I>(
    instruments: I,
) -> impl OrderedMatchGroupsServicePort + ObservationServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    OrderedMatchGroupsService::new(instruments)
}
