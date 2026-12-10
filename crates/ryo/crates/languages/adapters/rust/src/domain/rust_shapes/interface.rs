//! Contract for preparing per-file expression-shape equivalence classes.

use crate::domain::model::types::ReadIndexes;
use ryo_language::{ShapeClasses, Symbols, Tree};

/// Builds structural shape classes over a Rust file's syntax tree.
pub(crate) trait RustShapes {
    /// Lazily builds and borrows structural shape classes for `tree`.
    fn prepare<'a>(
        &self,
        tree: &Tree<'_>,
        indexes: &'a ReadIndexes,
        symbols: &mut Symbols,
    ) -> Option<ShapeClasses<'a>>;
}
