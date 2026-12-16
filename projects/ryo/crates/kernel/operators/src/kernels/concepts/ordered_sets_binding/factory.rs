//! Select the paired operations for a worker's set kernels.
use super::interface::OrderedSetsBindingServicePort;
use super::service::OrderedSetsBindingService;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Bind ordered operations to the caller's column implementation and observer.
pub fn new<I, B, W>(
    kit: I,
    paired: B,
    writers: W,
) -> impl OrderedSetsBindingServicePort + ObservationServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    B: PairedBindingServicePort + Clone + Send + Sync,
    W: WritersServicePort + Clone + Send + Sync,
{
    OrderedSetsBindingService::new(kit, paired, writers)
}
