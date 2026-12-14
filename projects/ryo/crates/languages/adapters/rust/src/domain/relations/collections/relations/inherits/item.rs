//! The `inherits` relation of the language: a supertrait a trait requires, and a trait an `impl` implements, for whatever type.

use crate::domain::declarations::interface::WriteDeclarations;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Dictionary, FillItem, Inherits, InheritsRow, Rows};

/// The reader implementing the `inherits` relation's rows.
pub(crate) struct InheritsItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> InheritsItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteDeclarations> FillItem for InheritsItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Inherits;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<InheritsRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(InheritsItem.fill)
            )),
            &[],
            || {
                self.writer.inherits_rows(file.into(), words, rows);
            },
        );
    }
}
