//! Native HTML tokenizer and tree-construction diagnostics, retained beside the recovered DOM.

use crate::domain::file_view::types::HtmlFile;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService, SyntaxError};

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

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file<'f>(HtmlFile<'f, I>) |file, words, rows, kit| {
        DiagnosticRowsService::new(kit).write_diagnostics(file.tree, file.file, words, rows);
    }
}
