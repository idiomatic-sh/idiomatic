//! Configure selection dispatch.
use super::service::SelectionBindingService;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use instrumentation::Instruments;

/// Select paired-first dispatch and the nested band strategy for this worker.
pub fn new<I, B>(kit: I, bands: B) -> impl SelectionBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
    B: BandBindingServicePort + Clone + Send + Sync,
{
    SelectionBindingService::new(kit, bands)
}
