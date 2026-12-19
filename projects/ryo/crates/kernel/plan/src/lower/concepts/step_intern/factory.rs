//! Intern operations for the selected lowering graph.
use super::interface::StepInternServicePort;
use super::service::StepInternService;
use crate::lower::concepts::canonical::interface::SelectNormalizationServicePort;
use instrumentation::Instruments;

/// Bind the recorder and selected collaborators.
pub fn new(
    instruments: impl Instruments,
    normalization: impl SelectNormalizationServicePort,
) -> impl StepInternServicePort {
    StepInternService::new(instruments, normalization)
}
