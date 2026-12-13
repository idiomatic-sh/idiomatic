//! Contract for extracting module facts and import specifiers from a parsed Rust file.

use crate::domain::fact_notes::types::Note;
use ryo_language::{Flag, Position, Tree};

/// Operations extracting module notes and `#[path = ...]` specifiers from a syntax tree.
pub(crate) trait FactExtraction {
    /// Reports whether the string literal at `at` is a `#[path = "..."]` module import specifier.
    fn specifier(&self, tree: &Tree<'_>, at: Position) -> Flag;
}

/// Extract a complete file note before passing it to the codec.
pub(crate) trait ExtractNote {
    /// Extracts module declarations and written paths from `tree`.
    fn note_of<'a>(&self, tree: &Tree<'a>) -> Note<'a>;
}
