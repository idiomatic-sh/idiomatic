//! Contract for extracting per-file module specifier notes and classifying import specifier literals.

use super::types::Note;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Flag, Position};

/// Operations extracting module-import notes from a TypeScript syntax tree.
pub(crate) trait FactNotes {
    /// Collects every module imported by a string specifier in `tree`, in source order.
    fn noted(&self, tree: &TypeScriptFile<'_>) -> Note;

    /// Whether the string literal at `at` is an import specifier.
    fn specifier(&self, tree: &TypeScriptFile<'_>, at: Position) -> Flag;
}
