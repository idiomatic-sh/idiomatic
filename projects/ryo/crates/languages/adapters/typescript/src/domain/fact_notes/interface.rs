//! Contract for extracting per-file module specifier notes and classifying import specifier literals.

use super::types::Note;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Flag, Position};

/// Operations extracting module-import notes from a TypeScript syntax tree.
pub(crate) trait FactNotes {
    /// Project-note extraction bound to the provider's instruments.
    type Extractor<I: ryo_language::Instruments>: ExtractNote;

    /// Bind a project-note extractor when linking this provider.
    fn extractor<I>(&self, instruments: I) -> Self::Extractor<I>
    where
        I: ryo_language::Instruments;

    /// Whether the string literal at `at` is an import specifier.
    fn specifier(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag;
}

/// Extract a complete file note before passing it to the codec.
pub(crate) trait ExtractNote {
    /// Collects every module imported by a string specifier in `tree`, in source order.
    fn noted(&self, tree: &TypeScriptFile<'_, impl ryo_language::Instruments>) -> Note;
}
