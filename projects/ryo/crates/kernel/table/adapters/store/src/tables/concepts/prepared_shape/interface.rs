//! Retain a worker-local shape.

use super::types::PreparedShape;
use ryo_table::Shape;

/// Retain a worker-local shape.
pub(crate) trait PrepareShape {
    /// Prepare worker-local handles retaining the supplied schema.
    fn open(&self, shape: &Shape) -> PreparedShape;
}
