//! The `resolves` relation of the language: each type written as a path of one name, with the declaration, import or type parameter
//! that binds the name where it is written.
use crate::domain::file_view::types::FileParts;
use crate::domain::resolutions::interface::ResolutionsServicePort;

use ryo_language::Resolves;

/// The reader implementing the `resolves` relation's rows.
pub(super) struct ResolvesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ResolvesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    ResolvesItem<I, W: ResolutionsServicePort> => Resolves,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.resolves_rows(file.into(), words) { rows.write(row); }

    }
}
