//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::types::IndexedFile;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService};

/// Reads the `syntax-error` rows of one Python file from its syntax tree.
pub(super) struct SyntaxErrorItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> SyntaxErrorItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `syntax-error` from the walked file: every row of the file, once.
impl<I: ryo_language::Instruments> ryo_language::FillItem for SyntaxErrorItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::SyntaxError;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            // One row for each thing the parser and the language said of the file, in the order the walk recorded them.
            DiagnosticRowsService::new(kit).write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
        }
    }
}
