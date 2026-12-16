//! Choose the ordered matcher before opening either input.
use super::service::ColumnsService;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;

/// Install the pairing observer and both policies once, before borrowing either input.
pub fn new<I, M, G>(
    kit: I,
    matcher: M,
    groups: G,
) -> impl PairedBindingServicePort<Matcher = M, PairKit = I>
+ ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    G: RowGroupsServicePort + Clone + Send + Sync,
    M: OrderedMatchGroupsServicePort + Clone + Send + Sync,
{
    ColumnsService::new(kit, matcher, groups)
}
