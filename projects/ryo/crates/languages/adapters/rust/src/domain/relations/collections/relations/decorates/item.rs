//! The `decorates` relation of the language: an attribute of the declaration it is on, by the path it names and the arguments it passes, in its place.

use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::{Decorates, DecoratesRow, Dictionary, FillItem, Rows};

/// The reader implementing the `decorates` relation's rows.
pub(super) struct DecoratesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> DecoratesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: ReferencesServicePort> FillItem for DecoratesItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Decorates;

    ryo_language::fills! {
        method DecoratesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<DecoratesRow>,
        ) {
            for row in self.writer.decorates_rows(file.into(), words) { rows.write(row); }
        }
    }
}
