//! The `annotates` relation of the language: the type each named parameter, function result and single-name `let`, `const` and `static` is annotated with, as written.

use crate::domain::bindings::interface::WriteBindings;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Annotates, AnnotatesRow, Dictionary, FillItem, Rows};

/// The reader implementing the `annotates` relation's rows.
pub(crate) struct AnnotatesItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> AnnotatesItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteBindings> FillItem for AnnotatesItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Annotates;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<AnnotatesRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(AnnotatesItem.fill)
            )),
            &[],
            || {
                self.writer.annotates_rows(file.into(), words, rows);
            },
        );
    }
}
