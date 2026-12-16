//! Configure selection dispatch.
use super::service::SelectionBindingService;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use instrumentation::Instruments;

/// Select paired-first dispatch and the nested band strategy for this worker.
pub fn new<I, B, C, F>(
    kit: I,
    bands: B,
    candidates: C,
    flat: F,
) -> impl SelectionBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
    B: BandBindingServicePort + Clone + Send + Sync,
    C: CandidateCursorServicePort + Clone + Send + Sync,
    F: FlatEvalServicePort + Clone + Send + Sync,
{
    SelectionBindingService::new(kit, bands, candidates, flat)
}
