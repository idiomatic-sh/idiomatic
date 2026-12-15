//! Operations for prepared shape.
use super::types::PreparedShape;
use ryo_table::table::schema::Shape;

/// Intern table shapes for repeated writes.
pub(crate) trait PreparedShapeServicePort {
    /// Prepare the canonical shape for repeated writes.
    fn open(&self, shape: &Shape) -> PreparedShape;
}
