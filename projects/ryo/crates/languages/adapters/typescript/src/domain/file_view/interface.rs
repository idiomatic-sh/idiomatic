//! Contract for reading a walked TypeScript file's numbered tree for relation fillers.

use super::types::{OpenedTree, TypeScriptFile};
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Position, Symbol};

/// Helper reads over a walked `TypeScriptFile`.
pub(crate) trait FileView {
    /// Diagnostics from the file's parser and semantic pass.
    type Diagnostics<'i, I: ryo_language::Instruments + 'i>: WriteDiagnostics;
    /// Borrow the worker's kit to project diagnostics.
    fn diagnostics<'i, I>(&self, instruments: &'i I) -> Self::Diagnostics<'i, I>
    where
        I: ryo_language::Instruments;

    /// File completion bound to the provider's measuring kit.
    type Opener<I: ryo_language::Instruments>: OpenFile<I>;

    /// Bind a handle for opening files throughout the linked provider's lifetime.
    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments;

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
