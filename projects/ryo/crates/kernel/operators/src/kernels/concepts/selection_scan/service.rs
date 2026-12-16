//! Dispatch a selection over its bound projection paths.
use super::types::{ScanReadiness, SelectSpec};
use crate::kernels::concepts::band::schema::BandHandled;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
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

impl<'a, I: Instruments, W: ObservationServicePort<Kit = I>, P> SelectionScanService<'a, W, P> {
    /// Borrow the selected observer for exactly one set of open paths.
    pub(super) const fn new(kit: &'a I, paths: P) -> Self {
        Self { kit, paths }
    }
}

impl<'a, W: ObservationServicePort, P> From<(&'a W, P)> for SelectionScanService<'a, W, P> {
    fn from((binding, paths): (&'a W, P)) -> Self {
        Self::new(binding.operation_observer(), paths)
    }
}

impl<'scan, W: ObservationServicePort, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for SelectionScanService<'scan, W, P>
{
    type Kit = W::Kit;
    fn observer(&self) -> &'scan W::Kit {
        self.kit
    }
    fn empty_input(&self) -> ScanReadiness {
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
pub(super) struct SelectionBindingService<I, B, C, F> {
    /// Observer selected by the composition root.
    kit: I,
    /// Chosen dispatch for two source readers.
    bands: B,
    /// Reader paths selected by the caller.
    candidates: C,
    /// Compiler used by general and paired scans.
    flat: F,
}

impl<
    I: Instruments,
    B: BandBindingServicePort,
    C: CandidateCursorServicePort,
    F: FlatEvalServicePort,
> SelectionBindingService<I, B, C, F>
{
    /// Retain the worker dependencies selected by the caller.
    pub(super) const fn new(kit: I, bands: B, candidates: C, flat: F) -> Self {
        Self {
            kit,
            bands,
            candidates,
            flat,
        }
    }
}

impl<I: Instruments, B, C, F> ObservationServicePort for SelectionBindingService<I, B, C, F> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}

impl<
    I: Instruments,
    B: BandBindingServicePort,
    C: CandidateCursorServicePort,
    F: FlatEvalServicePort,
> SelectionBindingServicePort for SelectionBindingService<I, B, C, F>
{
    type Band = B;
    fn bands(&self) -> &B {
        &self.bands
    }
    type Candidates = C;
    fn candidates(&self) -> &Self::Candidates {
        &self.candidates
    }
    type Flat = F;
    fn flat(&self) -> &Self::Flat {
        &self.flat
    }
    type Scan<'scan, P>
        = SelectionScanService<'scan, Self, P>
    where
        Self: 'scan,
        P: SelectionPathsServicePort + 'scan;
}
