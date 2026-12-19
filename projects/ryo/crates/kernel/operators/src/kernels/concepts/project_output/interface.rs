//! Contract for selecting a worker's projection deduplication writer.
use crate::kernels::concepts::unary_binding::interface::ProjectionOutput;
use instrumentation::Instruments;

/// Retain the recorder bound to the worker's projection writer.
pub trait ProjectOutputServicePort: ProjectionOutput {
    /// Recorder used to observe projection execution.
    type Kit: Instruments;

    /// Borrow the recorder retained by this projection policy.
    fn observer(&self) -> &Self::Kit;
}
