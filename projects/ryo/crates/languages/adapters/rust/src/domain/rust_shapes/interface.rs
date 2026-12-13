//! Contract for preparing per-file expression-shape equivalence classes.

use crate::domain::model::types::ReadIndexes;
use ryo_language::{ShapeClasses, Symbols, Tree};

/// Builds structural shape classes over a Rust file's syntax tree.
pub(crate) trait RustShapes {
    /// Read an expression's representative from a prepared index.
    fn shape_class_at(
        &self,
        classes: &ShapeClasses<'_>,
        at: ryo_language::Position,
    ) -> ryo_language::ShapeClass;

    /// Lazily builds and borrows structural shape classes for `tree`.
    fn prepare<'a>(
        &self,
        tree: &Tree<'_>,
        indexes: &'a ReadIndexes,
        symbols: &mut Symbols,
    ) -> Option<ShapeClasses<'a>>;
}
