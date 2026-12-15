//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.
use crate::types::IndexedFile;
use ryo_language::{DiagnosticRows, FillItem, Instruments, SyntaxError};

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
impl<I: Instruments, D: DiagnosticRows> FillItem for SyntaxErrorItem<I, D> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = SyntaxError;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            // One row for each thing the parser and the language said of the file, in the order the walk recorded them.
            self.diagnostics.write_diagnostics(ryo_language::FileDiagnostics::from(file.syntax.table), file.syntax.file, words, rows);
        }
    }
}
