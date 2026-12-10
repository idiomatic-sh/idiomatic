//! Contract for reading a walked TypeScript file's numbered tree for relation fillers.

use super::types::TypeScriptFile;
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Position, Symbol};

/// Helper reads over a walked `TypeScriptFile`.
pub(crate) trait FileView {
    /// Iterates elements whose kind is in `kinds`, in tree order per kind.
    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f;

    /// Source text spanned by `at`, or empty if the span is out of bounds or not UTF-8.
    fn written<'f>(&self, file: &TypeScriptFile<'f>, at: Position) -> NameText<'f>;

    /// Node cell encoding `(file.file, at)`.
    fn node_cell(&self, file: &TypeScriptFile<'_>, at: Position) -> NodeId;

    /// Byte span of element `at`.
    fn span_at(&self, file: &TypeScriptFile<'_>, at: Position) -> ByteSpan;

    /// Interns `text` in the per-file `words` dictionary as a `Symbol`.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;
}
