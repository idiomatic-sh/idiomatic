//! Projection of parser diagnostics into syntax-error relation rows.

use ryo_relations::{catalog::schema::SyntaxErrorRow, cells::types::FileId};
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::Diagnostic;

/// Emits all parser diagnostics of a walked file in their original order.
pub trait DiagnosticsServicePort {
    /// Intern message and metadata spellings and preserve file-local diagnostic ordinals.
    /// Consume or drop the iterator on the opening thread before closing any enclosing span.
    fn write_diagnostics<'a>(
        &'a self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>> + 'a,
        file: FileId,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = SyntaxErrorRow> + 'a;
    /// Project syntax errors when the enclosing connection already accounts for its batch.
    fn syntax_error_rows<'a>(
        &'a self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>> + 'a,
        file: FileId,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = SyntaxErrorRow> + 'a;
}
