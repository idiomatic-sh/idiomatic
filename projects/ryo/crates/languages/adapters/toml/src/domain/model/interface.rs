//! Contract for resetting reusable TOML document model storage between files.

use super::types::TomlModel;

/// Operations managing the reusable TOML model buffers.
pub(crate) trait ModelServicePort {
    /// Clears all tables in `model` while retaining their allocated capacities.
    fn clear(&self, model: &mut TomlModel);
}
