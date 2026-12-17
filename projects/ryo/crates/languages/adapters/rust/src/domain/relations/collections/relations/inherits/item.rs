//! The `inherits` relation of the language: a supertrait a trait requires, and a trait an `impl` implements, for whatever type.
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::file_view::types::FileParts;

use ryo_language::Inherits;

/// The reader implementing the `inherits` relation's rows.
pub(super) struct InheritsItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> InheritsItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    InheritsItem<I, W: DeclarationsServicePort> => Inherits,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.inherits_rows(file,words) { rows.write(row); }

    }
}
