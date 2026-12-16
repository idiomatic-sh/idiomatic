//! Dispatch a selection over its bound projection paths.
use super::types::{ScanInputs, SelectSpec};
use crate::kernels::concepts::band::schema::BandHandled;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// A selection strategy over one set of opened paths.
pub(super) struct SelectionScanService<'a, W: ObservationServicePort, P> {
    /// Recorder selected before the scan opened.
    kit: &'a W::Kit,
    /// Paths with shared state and file-local projection.
    paths: P,
}

impl<'a, W: ObservationServicePort, P> SelectionScanService<'a, W, P> {
    /// Borrow the selected observer for exactly one set of open paths.
    pub(super) fn new(worker: &'a W, paths: P) -> Self {
        Self {
            kit: worker.operation_observer(),
            paths,
        }
    }
}

impl<'a, W: ObservationServicePort, P> From<(&'a W, P)> for SelectionScanService<'a, W, P> {
    fn from((binding, paths): (&'a W, P)) -> Self {
        Self::new(binding, paths)
    }
}

impl<'scan, W: ObservationServicePort, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for SelectionScanService<'scan, W, P>
{
    type Kit = W::Kit;
    fn observer(&self) -> &'scan W::Kit {
        self.kit
    }
    fn empty_input(&self) -> ScanInputs {
        self.paths.empty_input()
    }
    fn scan(mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::scan)).into(), || {
                if self.paths.run_select_pair(spec)? == BandHandled::Handled {
                    return Ok(());
                }
                self.paths.run_select_general(spec)
            })
    }
}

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

impl<I: Instruments, B> ObservationServicePort for SelectionBindingService<I, B> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}

impl<I: Instruments, B: BandBindingServicePort> SelectionBindingServicePort
    for SelectionBindingService<I, B>
{
    type Band = B;
    fn bands(&self) -> &B {
        &self.bands
    }
    type Scan<'scan, P>
        = SelectionScanService<'scan, Self, P>
    where
        Self: 'scan,
        P: SelectionPathsServicePort + 'scan;
}
