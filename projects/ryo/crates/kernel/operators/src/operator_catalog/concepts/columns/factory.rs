//! Choose the ordered matcher before opening either input.
use super::service::ColumnsService;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;

/// Retain the caller's ordered matcher and its instruments across borrowed column sessions.
pub fn new<M, G>(
    matcher: M,
    groups: G,
) -> impl PairedBindingServicePort<Matcher = M> + Clone + Send + Sync
where
    G: RowGroupsServicePort + Clone + Send + Sync,
    M: OrderedMatchGroupsServicePort + ObservationServicePort + Clone + Send + Sync,
{
    ColumnsService::new(matcher.operation_observer().clone(), matcher, groups)
}
