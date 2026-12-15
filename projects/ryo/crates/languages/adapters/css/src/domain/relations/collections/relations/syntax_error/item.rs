//! The `syntax_error` relation of the language: every error the parser recovered from, and every token its tokenizer could not
//! read, kept beside the recovered tree.

use crate::domain::file_view::types::CssFile;
use ryo_language::SyntaxError;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct SyntaxErrorItem<I, D> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Projects diagnostics using this worker’s dictionary service.
    diagnostics: D,
}

impl<I, D> SyntaxErrorItem<I, D> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, diagnostics: D) -> Self {
        Self {
            instruments,
            diagnostics,
        }
    }
}

impl<I, D: ryo_language::DiagnosticRows> FillItem for SyntaxErrorItem<I, D>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = SyntaxError;
    type File<'a> = CssFile<'a>;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.diagnostics.write_diagnostics(ryo_language::FileDiagnostics::from(file.syntax.table), file.syntax.file, words, rows);
        }
    }
}
