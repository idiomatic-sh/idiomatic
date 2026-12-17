//! Append a validated batch in order and retain available buffer capacity.
use super::types::ProjectFileRows;

/// Append a validated batch in order and retain available buffer capacity.
pub trait ProjectRowsServicePort {
    /// Append a validated batch in order and retain available buffer capacity.
    fn deliver(&self, rows: ProjectFileRows, destination: &mut ProjectFileRows);
}
