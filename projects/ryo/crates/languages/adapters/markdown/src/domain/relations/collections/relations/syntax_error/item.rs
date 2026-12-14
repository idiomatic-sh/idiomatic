//! The `syntax_error` relation of the language: every diagnostic of the reading, kept beside the tree. `CommonMark` reads every text
//! as a document, so the one error is bytes that are not UTF-8 text.

use crate::domain::file_view::types::{FileViews, MarkdownFile};
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService, SyntaxError};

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

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file<'f>(MarkdownFile<'f, FileViews<I>, I>) |file, words, rows, kit| {
        DiagnosticRowsService::new(kit).write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
