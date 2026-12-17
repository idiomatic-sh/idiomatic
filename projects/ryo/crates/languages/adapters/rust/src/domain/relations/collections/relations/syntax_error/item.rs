//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.
use crate::domain::file_view::types::FileParts;
use crate::domain::syntax_rows::interface::SyntaxRowsServicePort;

use ryo_language::SyntaxError;

/// The reader implementing the `syntax_error` relation's rows.
pub(super) struct SyntaxErrorItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> SyntaxErrorItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    SyntaxErrorItem<I, W: SyntaxRowsServicePort> => SyntaxError,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.syntax_error_rows(file.into(), words) { rows.write(row); }

    }
}
