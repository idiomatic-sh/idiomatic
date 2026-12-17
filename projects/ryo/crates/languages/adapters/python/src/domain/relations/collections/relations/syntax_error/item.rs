//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.
use crate::domain::model_view::types::PythonFile;
use ryo_language::SyntaxError;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;

/// Reads the `syntax-error` rows of one Python file from its syntax tree.
pub(super) struct SyntaxErrorItem<I, D> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Projects diagnostics using this worker’s dictionary service.
    diagnostics: D,
}

impl<I, D> SyntaxErrorItem<I, D> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, diagnostics: D) -> Self {
        Self {
            instruments,
            diagnostics,
        }
    }
}

// The engine fills `syntax-error` from the walked file: every row of the file, once.
ryo_language::fills! {
    SyntaxErrorItem<I, D: DiagnosticRows> => SyntaxError, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            // One row for each thing the parser and the language said of the file, in the order the walk recorded them.
            for row in owner.diagnostics.write_diagnostics(ryo_language::DiagnosticRows::from(file.syntax.table), file.syntax.file, words) {rows.write(row);}
        }
}
