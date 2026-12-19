//! Apply the selected band strategy to an open request.
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// Try a sorted band before falling back to a pushed pair.
#[derive(Clone)]
pub(super) struct BandService<I, P> {
    /// Observer retained by the selected binding.
    kit: I,
    /// Paths over the caller's current reader pair.
    paths: P,
}

impl<I: Instruments> BandService<I, ()> {
    /// Retain the worker observer until an opened pair supplies its paths.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, paths: () }
    }
}

impl<I: Instruments, P: BandPathsServicePort> BandServicePort for BandService<&I, P> {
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

/// The worker owns the observer before any reader pair is opened. Each
/// dispatched scan borrows this observer and owns its own opened paths.
impl<I: Instruments> BandBindingServicePort for BandService<I, ()> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Pair<'scan, P>
        = BandService<&'scan I, P>
    where
        Self: 'scan,
        P: BandPathsServicePort + 'scan;
}

impl<'a, I: Instruments, B: BandBindingServicePort<Kit = I>, P> From<(&'a B, P)>
    for BandService<&'a I, P>
{
    fn from((binding, paths): (&'a B, P)) -> Self {
        Self {
            kit: binding.observer(),
            paths,
        }
    }
}
