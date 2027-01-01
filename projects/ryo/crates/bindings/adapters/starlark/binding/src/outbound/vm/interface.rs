//! Outbound port contract isolating the host script VM.

use super::types::{VmBatchOutcomes, VmBatchRequest};
use ryo_bindings::binding::errors::BindingError;

/// Outbound port evaluating library graphs and isolated per-rule script modules.
pub(crate) trait VmOutboundPort: Send + Sync {
    /// Evaluate every rule slot in `batch` and return per-slot query or fault outcomes.
    ///
    /// # Errors
    /// Returns [`BindingError`] when shared library parsing, linting, import resolution, or freezing fails.
    fn evaluate_batch(&self, batch: VmBatchRequest<'_>) -> Result<VmBatchOutcomes, BindingError>;
}
