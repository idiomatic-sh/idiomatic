//! The `annotates` relation of the language: the type each named parameter, function result and single-name `let`, `const` and `static` is annotated with, as written.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Annotates;

/// The reader implementing the `annotates` relation's rows.
pub(super) struct AnnotatesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> AnnotatesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    AnnotatesItem<I, W: BindingsServicePort> => Annotates,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.annotates_rows(file,words) { rows.write(row); }

    }
}
