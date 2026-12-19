//! Unfold operations for the selected lowering graph.
use super::interface::UnfoldServicePort;
use super::service::UnfoldService;
use crate::lower::concepts::canonical::interface::ProjectionColumnsServicePort;
use instrumentation::Instruments;

/// Bind the recorder and selected collaborators.
pub fn new(
    instruments: impl Instruments,
    normalization: impl ProjectionColumnsServicePort,
) -> impl UnfoldServicePort {
    UnfoldService::new(instruments, normalization)
}
