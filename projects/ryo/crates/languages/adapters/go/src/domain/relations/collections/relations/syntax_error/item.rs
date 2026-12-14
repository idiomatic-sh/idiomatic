//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree; of a `go.mod`,
//! what the language says of it as `golang.org/x/mod/modfile` would.

use ryo_language::FillItem;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService, SyntaxError};

/// The reader the `walk` use case hands the `syntax_error` relation to, which reads its rows from a file's tree.
pub(super) struct SyntaxErrorItem<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I> SyntaxErrorItem<I> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> FillItem for SyntaxErrorItem<I> {
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = SyntaxError;
    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::SyntaxErrorRow>,
        ) {
            DiagnosticRowsService::new(&self.instruments).write_diagnostics(file.tree.table, file.tree.file, words, rows);
        }
    }
}
