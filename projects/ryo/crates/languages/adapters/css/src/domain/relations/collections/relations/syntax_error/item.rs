//! The `syntax_error` relation of the language: every error the parser recovered from, and every token its tokenizer could not
//! read, kept beside the recovered tree.

use crate::domain::file_view::types::CssFile;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService, SyntaxError};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct SyntaxErrorItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> SyntaxErrorItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for SyntaxErrorItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = SyntaxError;
    type File<'a> = CssFile<'a, I>;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            DiagnosticRowsService::new(kit).write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
        }
    }
}
