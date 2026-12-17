//! The `assigns` relation of the language: the string literal a single-name `let` binds, linked to the binding and the literal.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::Assigns;

/// The reader implementing the `assigns` relation's rows.
pub(super) struct AssignsItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> AssignsItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    AssignsItem<I, W: BindingsServicePort> => Assigns,
    file<'f>(FileParts<'f>) |file, _words, rows, _kit, owner| {
        for row in owner.writer.assigns_rows(file) { rows.write(row); }

    }
}
