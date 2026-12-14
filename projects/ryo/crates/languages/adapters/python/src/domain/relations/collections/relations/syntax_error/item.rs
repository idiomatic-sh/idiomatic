//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::types::IndexedFile;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService};

/// Reads the `syntax-error` rows of one Python file from its syntax tree.
pub(crate) struct SyntaxErrorItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> SyntaxErrorItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `syntax-error` from the walked file: every row of the file, once.
ryo_language::fills! {
    SyntaxErrorItem<I> => ryo_language::SyntaxError, file<'f>(IndexedFile<'f, I>) |file, words, rows, kit| {
        // One row for each thing the parser and the language said of the file, in the order the walk recorded them.
        DiagnosticRowsService::new(kit).write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
