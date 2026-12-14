//! Contract for resetting per-file JSON model buffers between files.

use super::types::JsonModel;

/// Resets per-file model buffers while retaining their allocated capacity.
pub(crate) trait ModelServicePort: Send + Sync + 'static {
    /// Clears cached ordinals and line starts for the next file.
    fn clear(&self, model: &mut JsonModel);
}
