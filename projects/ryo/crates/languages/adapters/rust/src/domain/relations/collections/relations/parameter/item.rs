//! The `parameter` relation of the language: a parameter of a function, a method or a closure.

use crate::domain::bindings::interface::WriteBindings;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Dictionary, FillItem, Parameter, ParameterRow, Rows};

/// The reader implementing the `parameter` relation's rows.
pub(crate) struct ParameterItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ParameterItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteBindings> FillItem for ParameterItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Parameter;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<ParameterRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ParameterItem.fill)
            )),
            &[],
            || {
                self.writer.parameter_rows(file.into(), words, rows);
            },
        );
    }
}
