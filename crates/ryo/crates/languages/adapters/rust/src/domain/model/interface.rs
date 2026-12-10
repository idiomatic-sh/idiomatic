//! Contract for resetting per-file read indexes between files.

use super::types::ReadIndexes;

/// Resets per-file read indexes while retaining buffer capacity.
pub(crate) trait Model {
    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);
}
