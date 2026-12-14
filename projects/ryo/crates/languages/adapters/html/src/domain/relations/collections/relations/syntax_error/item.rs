//! Native HTML tokenizer and tree-construction diagnostics, retained beside the recovered DOM.

use crate::domain::file_view::types::HtmlFile;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService, SyntaxError};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the `syntax_error` relation is registered on.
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
    type File<'a> = HtmlFile<'a, I>;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            DiagnosticRowsService::new(kit).write_diagnostics(file.tree, file.file, words, rows);
        }
    }
}
