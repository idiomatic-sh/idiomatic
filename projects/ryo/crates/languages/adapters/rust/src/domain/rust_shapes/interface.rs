//! Contract for preparing per-file expression-shape equivalence classes.

use crate::domain::model::types::ReadIndexes;
use ryo_language::Position;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::shapes::types::PreparedShapes;
use ryo_language::author::concepts::shapes::types::ShapeClass;
use ryo_language::author::concepts::shapes::types::ShapeClasses;
use ryo_language::author::concepts::symbol_table::types::Symbols;

/// Builds structural shape classes over a Rust file's syntax tree.
pub(crate) trait RustShapesServicePort {
    /// Lazily builds and borrows structural shape classes for `tree`.
    fn prepare<'a>(
        &self,
        tree: &Tree<'_>,
        indexes: &'a ReadIndexes,
        symbols: &mut Symbols,
    ) -> PreparedShapes<'a>;

    /// Read the representative chosen by this worker's class builder.
    fn class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass;
}
