//! Configure selection dispatch.
use super::interface::SelectionBindingServicePort;
use super::service::SelectionBindingService;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::service::SelectionScanService;
use instrumentation::Instruments;

/// Select paired-first dispatch and the nested band strategy for this worker.
pub fn new<I, B>(kit: I, bands: B) -> impl SelectionBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
    B: BandBindingServicePort + Clone + Send + Sync,
{
    SelectionBindingService::new(kit, bands)
}

impl<'a, I: Instruments, B, P: SelectionPathsServicePort + 'a>
    From<(&'a SelectionBindingService<I, B>, P)> for SelectionScanService<'a, I, P>
{
    fn from((binding, paths): (&'a SelectionBindingService<I, B>, P)) -> Self {
        crate::kernels::concepts::selection_scan::factory::new(&binding.kit, paths)
    }
}
