//! The `parameter` relation of the language: a parameter of a function, a method or a closure.

use crate::domain::bindings::interface::WriteBindings;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::types::FileParts;
use ryo_language::{Dictionary, Parameter, ParameterRow, Rows};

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

impl<I: ryo_language::Instruments, W: WriteBindings> RustFill for ParameterItem<I, W> {
    type Relation = Parameter;

    fn fill(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
                self.writer.parameter_rows(file, words, rows);
            },
        );
    }
}
