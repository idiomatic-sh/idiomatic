//! Cse operations for the selected lowering graph.
use super::interface::CseServicePort;
use super::service::CseService;
use crate::lower::concepts::canonical::interface::ScanConditionServicePort;
use instrumentation::Instruments;

/// Bind the recorder and selected collaborators.
pub fn new(
    instruments: impl Instruments,
    normalization: impl ScanConditionServicePort,
) -> impl CseServicePort {
    CseService::new(instruments, normalization)
}
