//! Contract for reading a walked TypeScript file's numbered tree for relation fillers.

use super::types::{OpenedTree, TypeScriptFile};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Position, Symbol};

/// Helper reads over a walked `TypeScriptFile`.
pub(crate) trait FileView {
    /// Recorder used for opening the tree and writing diagnostics.
    type Kit: ryo_language::Instruments;
    /// Opens a tree on this worker.
    type Opener: OpenFile<Self::Kit>;
    /// Combines the parser's diagnostics with the worker's semantic diagnostics.
    type Diagnostics<D: ryo_language::DiagnosticRows>: WriteDiagnostics;

    /// Iterates elements whose kind is in `kinds`, in tree order per kind.
    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_, impl ryo_language::Instruments>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f;

    /// Source text spanned by `at`, or empty if the span is out of bounds or not UTF-8.
    fn written<'f>(
        &self,
        file: &TypeScriptFile<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'f>;

    /// Node cell encoding `(file.file, at)`.
    fn node_cell(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId;

    /// Byte span of element `at`.
    fn span_at(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan;

    /// Interns `text` in the per-file `words` dictionary as a `Symbol`.
    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;
}

/// Opens the shared numbered tree for the lazy TypeScript views.
pub(crate) trait OpenFile<I: ryo_language::Instruments> {
    /// Commit the writer and report the final size of the view.
    fn open<'f>(&self, writer: &'f mut ryo_language::FileTreeWriter<'_, I>) -> OpenedTree<'f, I>;
}

/// Whole-file syntax error projection.
pub(crate) trait WriteDiagnostics {
    /// Emit the file's syntax error rows in their original order.
    fn syntax_error_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::SyntaxErrorRow>,
    );
}
