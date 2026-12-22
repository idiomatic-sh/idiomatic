//! Structural representatives in node-prefix order.
use crate::domain::file_view::types::RustTree;
use crate::domain::model::types::{ReadIndexes, RustShapeClass};
use ryo_language::Position;
use ryo_language::author::concepts::keys::types::KeyBatch;

/// Resolve equivalent Rust nodes in a file.
pub(crate) trait RustShapesServicePort {
    /// Prepare representatives once per file.
    fn prepare(&self, tree: &RustTree<'_>, indexes: &mut ReadIndexes) -> KeyBatch;
    /// Return the representative of a classified node.
    fn class_at(&self, indexes: &ReadIndexes, at: Position) -> RustShapeClass;
}
