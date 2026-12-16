//! Apply the selected band strategy to an open request.
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest};
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// Try a sorted band before falling back to a pushed pair.
pub(super) struct BandService<'a, I, P> {
    /// Observer retained by the selected binding.
    kit: &'a I,
    /// Paths over the caller's current reader pair.
    paths: P,
}

impl<'a, I: Instruments, P> BandService<'a, I, P> {
    /// Bind a single reader pair for the complete dispatch.
    pub(super) const fn new(kit: &'a I, paths: P) -> Self {
        Self { kit, paths }
    }
}

impl<I: Instruments, P: BandPathsServicePort> BandServicePort for BandService<'_, I, P> {
    fn run_pair(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::run_pair)).into(),
            || match self.paths.sorted(request)? {
                BandHandled::Handled => Ok(BandHandled::Handled),
                BandHandled::Fallback => self.paths.pushed(request),
            },
        )
    }
}
