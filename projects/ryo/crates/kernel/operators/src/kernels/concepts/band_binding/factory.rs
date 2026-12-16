//! Configure band dispatch.
use super::interface::BandBindingServicePort;
use super::service::BandBindingService;
use instrumentation::Instruments;

/// Install sorted-band dispatch and the worker's observer.
pub fn new<I>(kit: I) -> impl BandBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    BandBindingService::new(kit)
}
