//! The `reference` relation of the language: a path used where it is not declared, by the name it writes.
use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;

use ryo_language::Reference;

/// The reader implementing the `reference` relation's rows.
pub(super) struct ReferenceItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ReferenceItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    ReferenceItem<I, W: ReferencesServicePort> => Reference,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.reference_rows(file.into(), words) { rows.write(row); }

    }
}
