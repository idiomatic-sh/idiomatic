//! Contract for extracting module facts and import specifiers from a parsed Rust file.

use crate::domain::fact_notes::types::Note;
use ryo_language::{Flag, Position, Tree};

/// Operations extracting module notes and `#[path = ...]` specifiers from a syntax tree.
pub(crate) trait FactExtraction {
    /// Project-note extraction bound to the provider's instruments.
    type Extractor<I: ryo_language::Instruments>: ExtractNote;

    /// Bind a project-note extractor when linking this provider.
    fn extractor<I>(&self, instruments: I) -> Self::Extractor<I>
    where
        I: ryo_language::Instruments;

    /// Reports whether the string literal at `at` is a `#[path = "..."]` module import specifier.
    fn specifier(&self, tree: &Tree<'_>, at: Position) -> Flag;
}

/// Extract a complete file note before passing it to the codec.
pub(crate) trait ExtractNote {
    /// Extracts module declarations and written paths from `tree`.
    fn note_of<'a>(&self, tree: &Tree<'a>) -> Note<'a>;
}
