//! The `static_call` relation of the language: a call whose callee is a path written out, or a method called by name.
use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;

use ryo_language::StaticCall;

/// The reader implementing the `static_call` relation's rows.
pub(super) struct StaticCallItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> StaticCallItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    StaticCallItem<I, W: ReferencesServicePort> => StaticCall,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.static_call_rows(file.into(), words) { rows.write(row); }

    }
}
