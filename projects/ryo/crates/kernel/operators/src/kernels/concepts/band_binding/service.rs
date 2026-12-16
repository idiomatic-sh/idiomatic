//! Configure band dispatch.
use super::interface::BandBindingServicePort;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use instrumentation::Instruments;

/// Recorded pair dispatch selected at worker construction.
#[derive(Clone)]
pub(super) struct BandBindingService<I> {
    /// Recorder shared across bound reader pairs.
    kit: I,
}

impl<I: Instruments> BandBindingService<I> {
    /// Retain the worker dependencies selected by the caller.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> BandBindingServicePort for BandBindingService<I> {
    fn bind<'scan, P>(&'scan self, paths: P) -> impl BandServicePort + 'scan
    where
        P: BandPathsServicePort + 'scan,
    {
        crate::kernels::concepts::band::factory::new(&self.kit, paths)
    }
}
