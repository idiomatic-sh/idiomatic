//! Contract for building, clearing, and querying expression-shape equivalence classes.

use super::types::{
    PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent, ShapeIndex, ShapeKey, ShapeStep,
};
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::keys::types::ShapeWord;
use ryo_table::table::types::Position;

/// Builds and queries per-file expression-shape classes lazily on a retained `ShapeIndex`.
pub trait Shapes {
    /// Reads the already-built shape class of `child` while constructing a parent node's key.
    fn child_class(&self, key: &ShapeKey<'_>, child: Position) -> ShapeClass;

    /// Empties `index` for the next file while keeping retained buffer capacities.
    fn clear_shapes(&self, index: &mut ShapeIndex);

    /// Appends `word` to the active node key, marking the key refused if allocation fails.
    fn push_shape_word(&self, key: &mut ShapeKey<'_>, word: ShapeWord);

    /// Reads the shape class of the element at `at` from a complete `ShapeClasses` borrow.
    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass;
}

/// Prepare a retained index with the recorder selected for a worker.
pub trait ShapesServicePort: Shapes {
    /// Lazily prepares expression-shape classes children-first over `elements` within `extent`.
    fn prepare_shapes<'a, Build>(
        &self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
        build: Build,
    ) -> PreparedShapes<'a>
    where
        Build: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep;
}
