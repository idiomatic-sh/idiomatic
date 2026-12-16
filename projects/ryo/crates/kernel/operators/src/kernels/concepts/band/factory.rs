//! Bind the selected strategy to one set of opened paths.
use super::service::BandService;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use instrumentation::Instruments;

/// Use the binding recorder throughout the request.
pub(crate) fn new<'scan, I, P>(kit: &'scan I, paths: P) -> impl BandServicePort + 'scan
where
    I: Instruments,
    P: BandPathsServicePort + 'scan,
{
    BandService::new(kit, paths)
}
