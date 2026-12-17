//! Intern operations for the selected lowering graph.
use super::interface::InternServicePort;
use super::service::InternService;
use crate::lower::concepts::canonical::interface::SelectNormalizationServicePort;
use instrumentation::Instruments;

/// Bind the recorder and selected collaborators.
pub fn new(
    instruments: impl Instruments,
    normalization: impl SelectNormalizationServicePort,
) -> impl InternServicePort {
    InternService::new(instruments, normalization)
}
