//! Select pair evaluation once for this worker.
use super::service::BandPathsService;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;

use instrumentation::Instruments;

/// Retain the caller's recorder across every sorted and pushed attempt.
pub fn new<I>(kit: I) -> impl BandPathBindingServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    BandPathsService::new(kit)
}
