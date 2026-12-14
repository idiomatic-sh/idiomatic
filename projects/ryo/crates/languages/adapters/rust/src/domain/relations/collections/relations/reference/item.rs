//! The `reference` relation of the language: a path used where it is not declared, by the name it writes.

use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::ReferencesServicePort;
use ryo_language::{Dictionary, FillItem, Reference, ReferenceRow, Rows};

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

impl<I: ryo_language::Instruments, W: ReferencesServicePort> FillItem for ReferenceItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Reference;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<ReferenceRow>,
        ) {
            for row in self.writer.reference_rows(file.into(), words) { rows.write(row); }
        }
    }
}
