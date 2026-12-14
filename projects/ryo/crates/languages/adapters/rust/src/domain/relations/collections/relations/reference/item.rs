//! The `reference` relation of the language: a path used where it is not declared, by the name it writes.

use crate::domain::file_view::types::FileParts;
use crate::domain::references::interface::WriteReferences;
use ryo_language::{Dictionary, FillItem, Reference, ReferenceRow, Rows};

/// The reader implementing the `reference` relation's rows.
pub(crate) struct ReferenceItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ReferenceItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteReferences> FillItem for ReferenceItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Reference;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<ReferenceRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ReferenceItem.fill)
            )),
            &[],
            || {
                self.writer.reference_rows(file.into(), words, rows);
            },
        );
    }
}
