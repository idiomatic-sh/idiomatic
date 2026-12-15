//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree; of a `go.mod`,
//! what the language says of it as `golang.org/x/mod/modfile` would.
use crate::domain::file_view::types::GoFile;
use ryo_language::{DiagnosticRows, FillItem, Instruments, SyntaxError};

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

impl<I: Instruments, D: DiagnosticRows> FillItem for SyntaxErrorItem<I, D> {
    type Instruments = I;
    type File<'a> = GoFile<'a>;
    type Relation = SyntaxError;
    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::SyntaxErrorRow>,
        ) {
            self.diagnostics.write_diagnostics(ryo_language::FileDiagnostics::from(file.tree.table), file.tree.file, words, rows);
        }
    }
}
