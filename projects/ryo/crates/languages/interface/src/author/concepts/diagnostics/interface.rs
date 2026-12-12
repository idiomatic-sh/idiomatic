//! Projection of parser diagnostics into syntax-error relation rows.

use ryo_relations::{FileId, Rows, syntax_error::SyntaxErrorRow};
use ryo_symbols::Dictionary;
use ryo_tree::FileTree;

/// Emits all parser diagnostics of a walked file in their original order.
pub trait DiagnosticRows {
    /// Intern message and metadata spellings and preserve file-local diagnostic ordinals.
    fn write_diagnostics(
        &self,
        tree: &FileTree,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );
}
