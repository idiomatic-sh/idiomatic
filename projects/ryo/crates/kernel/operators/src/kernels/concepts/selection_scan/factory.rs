//! Configure selection dispatch.
use super::service::SelectionScanService;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use instrumentation::Instruments;

/// Select paired-first dispatch and the nested band strategy for this worker.
pub fn new<I, B, C, F, A>(
    kit: I,
    bands: B,
    pair_paths: A,
    candidates: C,
    flat: F,
) -> impl SelectionBindingServicePort<Band = B, PairPaths = A, Candidates = C, Flat = F>
+ ObservationServicePort<Kit = I>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    A: BandPathBindingServicePort + Clone + Send + Sync,
    B: BandBindingServicePort + Clone + Send + Sync,
    C: CandidateCursorServicePort + Clone + Send + Sync,
    F: FlatEvalServicePort + Clone + Send + Sync,
{
    SelectionScanService::new(kit, bands, pair_paths, candidates, flat)
}
