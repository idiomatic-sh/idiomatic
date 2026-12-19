//! Configure band dispatch.
use super::service::BandService;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use instrumentation::Instruments;

/// Install sorted-band dispatch and the worker's observer.
pub fn new<I>(kit: I) -> impl BandBindingServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    BandService::new(kit)
}
