//! The `visibility` relation of the language: the visibility an item, a field or a variant is written with, as written.
use crate::domain::file_view::types::FileParts;
use crate::domain::visibilities::interface::VisibilitiesServicePort;

use ryo_language::Visibility;

/// The reader implementing the `visibility` relation's rows.
pub(super) struct VisibilityItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> VisibilityItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    VisibilityItem<I, W: VisibilitiesServicePort> => Visibility,
    file<'f>(FileParts<'f>) |file, words, rows, _kit, owner| {
        for row in owner.writer.visibility_rows(file,words) { rows.write(row); }

    }
}
