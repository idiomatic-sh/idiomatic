//! Configure selection dispatch.
use super::interface::SelectionBindingServicePort;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use instrumentation::Instruments;

/// A selection strategy shares its recorder and pair policy across requests.
#[derive(Clone)]
pub(super) struct SelectionBindingService<I, B> {
    /// Observer selected by the composition root.
    kit: I,
    /// Chosen dispatch for two source readers.
    bands: B,
}

impl<I: Instruments, B: BandBindingServicePort> SelectionBindingService<I, B> {
    /// Retain the worker dependencies selected by the caller.
    pub(super) const fn new(kit: I, bands: B) -> Self {
        Self { kit, bands }
    }
}

impl<I: Instruments, B: BandBindingServicePort> SelectionBindingServicePort
    for SelectionBindingService<I, B>
{
    type Band = B;
    fn bands(&self) -> &B {
        &self.bands
    }
    fn bind<'scan, P>(&'scan self, paths: P) -> impl SelectionScanServicePort<'scan> + 'scan
    where
        P: SelectionPathsServicePort + 'scan,
    {
        crate::kernels::concepts::selection_scan::factory::new(&self.kit, paths)
    }
}
