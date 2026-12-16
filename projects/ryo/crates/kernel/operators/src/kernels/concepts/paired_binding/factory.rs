//! Choose the ordered matcher before opening either input.
use super::interface::PairedBindingServicePort;
use super::service::PairedBindingService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;

/// Retain the caller's ordered matcher and its instruments across borrowed column sessions.
pub fn new<M>(matcher: M) -> impl PairedBindingServicePort + Clone + Send + Sync
where
    M: OrderedMatchGroupsServicePort + ObservationServicePort + Clone + Send + Sync,
{
    PairedBindingService::new(matcher)
}
