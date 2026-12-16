//! Select the paired operations for a worker's set kernels.
use super::interface::OrderedSetsBindingServicePort;
use super::service::OrderedSetsBindingService;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Bind ordered operations to the caller's column implementation and observer.
pub fn new<I, B, W, O>(
    kit: I,
    paired: B,
    writers: W,
    outputs: O,
) -> impl OrderedSetsBindingServicePort<Outputs = O>
+ ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    B: PairedBindingServicePort + Clone + Send + Sync,
    W: WritersServicePort + Clone + Send + Sync,
    O: OutputBindingServicePort + Clone + Send + Sync,
{
    OrderedSetsBindingService::new(kit, paired, writers, outputs)
}
