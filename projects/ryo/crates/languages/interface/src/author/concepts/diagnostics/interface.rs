//! Projection of parser diagnostics into syntax-error relation rows.

use ryo_relations::{
    catalog::types::SyntaxErrorRow, cells::types::FileId, row_writer::interface::Rows,
};
use ryo_symbols::Dictionary;
use ryo_tree::FileTree;

/// Emits all parser diagnostics of a walked file in their original order.
pub trait DiagnosticRows {
    /// Intern message and metadata spellings and preserve file-local diagnostic ordinals.
    fn write_diagnostics(
        &self,
        tree: &FileTree<impl instrumentation::Instruments>,
        file: FileId,
        words: &mut Dictionary<impl instrumentation::Instruments>,
        rows: &mut impl Rows<SyntaxErrorRow>,
    );
}
