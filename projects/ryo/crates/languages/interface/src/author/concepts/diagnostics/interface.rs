//! Projection of parser diagnostics into syntax-error relation rows.

use ryo_relations::{
    catalog::types::SyntaxErrorRow, cells::types::FileId, row_writer::interface::Rows,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::FileTree;

/// Emits all parser diagnostics of a walked file in their original order.
pub trait DiagnosticRows {
    /// Intern message and metadata spellings and preserve file-local diagnostic ordinals.
    fn write_diagnostics(
        &self,
        tree: &FileTree<impl instrumentation::Instruments>,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );
    /// Project syntax errors when the enclosing connection already accounts for its batch.
    fn syntax_error_rows(
        &self,
        tree: &FileTree<impl instrumentation::Instruments>,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );
}
