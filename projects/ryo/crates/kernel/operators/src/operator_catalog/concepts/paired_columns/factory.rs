//! Choose the ordered matcher before opening either input.
use super::service::PairedColumnsService;
use crate::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;

/// Install the pairing observer and all three policies once, before borrowing either input.
pub fn new<I, M, G, P>(
    kit: I,
    matcher: M,
    groups: G,
    probes: P,
) -> impl PairedBindingServicePort<Matcher = M, PairKit = I>
+ ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    P: CompositeProbeBindingServicePort + Clone + Send + Sync,
    G: RowGroupsServicePort + Clone + Send + Sync,
    M: OrderedMatchGroupsServicePort + Clone + Send + Sync,
{
    PairedColumnsService::new(kit, matcher, groups, probes)
}
