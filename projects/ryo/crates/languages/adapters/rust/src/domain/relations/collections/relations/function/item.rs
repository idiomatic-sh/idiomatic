//! The `function` relation of the language: every `fn` item with a name, free or associated, nested or not, is a row.
use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::ScopesServicePort;

use ryo_language::Function;

/// The reader implementing the `function` relation's rows.
pub(super) struct FunctionItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> FunctionItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    FunctionItem<I, W: ScopesServicePort> => Function,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.function_rows(file,words) { rows.write(row); }

    }
}
