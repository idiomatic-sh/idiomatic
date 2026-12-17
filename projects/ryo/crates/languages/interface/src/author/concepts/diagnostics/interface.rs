//! Projection of parser diagnostics into syntax-error relation rows.

use ryo_relations::{
    catalog::schema::SyntaxErrorRow, cells::types::FileId, rows::interface::RowsServicePort as Rows,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::Diagnostic;

/// Emits all parser diagnostics of a walked file in their original order.
pub trait DiagnosticRows {
    /// Intern message and metadata spellings and preserve file-local diagnostic ordinals.
    fn write_diagnostics<'a>(
        &self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>>,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );
    /// Project syntax errors when the enclosing connection already accounts for its batch.
    fn syntax_error_rows<'a>(
        &self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>>,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );
}
