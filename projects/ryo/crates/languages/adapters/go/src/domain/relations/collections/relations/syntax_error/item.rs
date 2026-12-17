//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree; of a `go.mod`,
//! what the language says of it as `golang.org/x/mod/modfile` would.

use crate::domain::file_view::types::GoFile;
use ryo_language::SyntaxError;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
/// The reader the `walk` use case hands the `syntax_error` relation to, which reads its rows from a file's tree.
pub(super) struct SyntaxErrorItem<I, D> {
    /// Worker recorder.
    instruments: I,
    /// Projects diagnostics using this worker’s dictionary service.
    diagnostics: D,
}
impl<I, D> SyntaxErrorItem<I, D> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, diagnostics: D) -> Self {
        Self {
            instruments,
            diagnostics,
        }
    }
}

ryo_language::fills! {
    SyntaxErrorItem<I,D:DiagnosticRows> => SyntaxError, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            for row in owner.diagnostics.write_diagnostics(ryo_language::DiagnosticRows::from(file.tree.table), file.tree.file, words) { rows.write(row); }
    }
}
