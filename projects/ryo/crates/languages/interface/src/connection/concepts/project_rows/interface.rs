//! Append a validated batch in order and retain available buffer capacity.
use super::types::ProjectFileRows;

/// Append a validated batch in order and retain available buffer capacity.
pub trait ProjectRowsServicePort: Send + Sync {
    /// Append a validated batch in order and retain available buffer capacity.
    fn deliver(&self, rows: ProjectFileRows, destination: &mut ProjectFileRows);
}
