//! Dispatch a selection over its bound projection paths.
use super::types::{ScanReadiness, SelectSpec};
use crate::kernels::concepts::band::schema::BandHandled;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// The worker retains path policies and each scan takes its opened paths.
#[derive(Clone)]
pub(super) struct SelectionScanService<I, Paths> {
    /// Observer selected by the composition root and borrowed during scans.
    kit: I,
    /// The worker's policies or their file-local paths.
    paths: Paths,
}

impl<'a, W: ObservationServicePort, P> From<(&'a W, P)> for SelectionScanService<&'a W::Kit, P> {
    fn from((binding, paths): (&'a W, P)) -> Self {
        Self {
            kit: binding.operation_observer(),
            paths,
        }
    }
}

impl<'scan, I: Instruments + 'scan, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for SelectionScanService<&'scan I, P>
{
    type Kit = I;
    fn observer(&self) -> &'scan I {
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

/// Path policies shared across selection requests.
#[derive(Clone)]
pub(super) struct PathPolicies<B, C, F, A> {
    /// Chosen dispatch for two source readers.
    bands: B,
    /// Worker-selected algorithms for both pair attempts.
    pair_paths: A,
    /// Reader paths selected by the caller.
    candidates: C,
    /// Compiler used by general and paired scans.
    flat: F,
}

impl<
    I: Instruments,
    B: BandBindingServicePort,
    A: BandPathBindingServicePort,
    C: CandidateCursorServicePort,
    F: FlatEvalServicePort,
> SelectionScanService<I, PathPolicies<B, C, F, A>>
{
    /// Retain the worker dependencies selected by the caller.
    pub(super) const fn new(kit: I, bands: B, pair_paths: A, candidates: C, flat: F) -> Self {
        Self {
            kit,
            paths: PathPolicies {
                bands,
                pair_paths,
                candidates,
                flat,
            },
        }
    }
}

impl<I: Instruments, B, C, F, A> ObservationServicePort
    for SelectionScanService<I, PathPolicies<B, C, F, A>>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}

impl<
    I: Instruments,
    B: BandBindingServicePort,
    A: BandPathBindingServicePort,
    C: CandidateCursorServicePort,
    F: FlatEvalServicePort,
> SelectionBindingServicePort for SelectionScanService<I, PathPolicies<B, C, F, A>>
{
    type Band = B;
    fn bands(&self) -> &B {
        &self.paths.bands
    }
    type PairPaths = A;
    fn pair_paths(&self) -> &Self::PairPaths {
        &self.paths.pair_paths
    }
    type Candidates = C;
    fn candidates(&self) -> &Self::Candidates {
        &self.paths.candidates
    }
    type Flat = F;
    fn flat(&self) -> &Self::Flat {
        &self.paths.flat
    }
    type Scan<'scan, P>
        = SelectionScanService<&'scan I, P>
    where
        Self: 'scan,
        P: SelectionPathsServicePort + 'scan;
}
